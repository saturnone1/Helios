/**
 * @file file_handler.cpp
 * @brief Definitions for file handling functions.
 */

// standard includes
#include <algorithm>
#include <atomic>
#include <cerrno>
#include <climits>
#include <cstddef>
#include <cstring>
#include <fcntl.h>
#include <filesystem>
#include <fstream>
#include <sys/stat.h>
#include <vector>

#ifdef _WIN32
  #include <io.h>
  #include <share.h>
  #include <Windows.h>
#else
  #include <unistd.h>
#endif

// local includes
#include "file_handler.h"
#include "logging.h"
#include "utility.h"
#include "uuid.h"

namespace file_handler {
#ifdef SUNSHINE_TESTS
  static std::atomic_bool fail_atomic_writes {false};  ///< Test-only injection of a persistence failure.

  void fail_atomic_writes_for_testing(bool fail) {
    fail_atomic_writes = fail;
  }
#endif
  std::mutex &state_file_mutex() {
    static std::mutex mutex;
    return mutex;
  }

  std::string get_parent_directory(const std::string &path) {
    // remove any trailing path separators
    std::string trimmed_path = path;
    while (!trimmed_path.empty() && trimmed_path.back() == '/') {
      trimmed_path.pop_back();
    }

    std::filesystem::path p(trimmed_path);
    return p.parent_path().string();
  }

  bool make_directory(const std::string &path) {
    // first, check if the directory already exists
    if (std::filesystem::exists(path)) {
      return true;
    }

    return std::filesystem::create_directories(path);
  }

  std::string read_file(const char *path) {
#ifdef _WIN32
    // Readers must permit a concurrent atomic rename, including during CreateFile.
    const auto handle = CreateFileW(std::filesystem::path(path).c_str(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, nullptr, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (handle == INVALID_HANDLE_VALUE) {
      return {};
    }
    auto close = util::fail_guard([&] {
      CloseHandle(handle);
    });
    std::string contents;
    std::array<char, 8192> buffer;
    DWORD count = 0;
    while (ReadFile(handle, buffer.data(), static_cast<DWORD>(buffer.size()), &count, nullptr)) {
      if (count == 0) {
        // Retain the previous text-mode API's CRLF normalization.
        std::size_t target = 0;
        for (std::size_t source = 0; source < contents.size(); ++source) {
          if (contents[source] != '\r' || source + 1 == contents.size() || contents[source + 1] != '\n') {
            contents[target++] = contents[source];
          }
        }
        contents.resize(target);
        return contents;
      }
      contents.append(buffer.data(), count);
    }
    return {};
#else
    if (!std::filesystem::exists(path)) {
      BOOST_LOG(debug) << "Missing file: " << path;
      return {};
    }

    std::ifstream in(path);
    return std::string {(std::istreambuf_iterator<char>(in)), std::istreambuf_iterator<char>()};
#endif
  }

  int write_file(const char *path, const std::string_view &contents) {
    std::ofstream out(path);

    if (!out.is_open()) {
      return -1;
    }

    out << contents;
    out.close();
    return out.fail() ? -1 : 0;
  }

  int write_file_atomic(const char *path, const std::string_view &contents) {
#ifdef SUNSHINE_TESTS
    if (fail_atomic_writes) {
      return -1;
    }
#endif
    namespace fs = std::filesystem;
    const fs::path destination(path);
    const fs::path temporary(destination.string() + "." + uuid_util::uuid_t::generate().string() + ".tmp");
    int descriptor = -1;
    auto close_file = [&]() {
      if (descriptor < 0) {
        return true;
      }
#ifdef _WIN32
      const auto result = _close(descriptor);
#else
      const auto result = ::close(descriptor);
#endif
      descriptor = -1;
      return result == 0;
    };
    std::error_code cleanup_error;
    auto cleanup = [&]() {
      close_file();
      fs::permissions(temporary, fs::perms::owner_write, fs::perm_options::add, cleanup_error);
      fs::remove(temporary, cleanup_error);
    };
    try {
#ifdef _WIN32
      // Acquire rename access when creating the file, so background readers cannot
      // start denying delete access between completing the write and committing it.
      const auto handle = CreateFileW(temporary.c_str(), GENERIC_WRITE | DELETE, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, nullptr, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, nullptr);
      if (handle == INVALID_HANDLE_VALUE) {
        return -1;
      }
      descriptor = _open_osfhandle(reinterpret_cast<std::intptr_t>(handle), _O_WRONLY | _O_BINARY);
      if (descriptor < 0) {
        CloseHandle(handle);
        cleanup();
        return -1;
      }
      const auto opened = true;
#else
      descriptor = ::open(temporary.c_str(), O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC, S_IRUSR | S_IWUSR);
      const auto opened = descriptor >= 0;
#endif
      if (!opened) {
        return -1;
      }
      // Keep private state private, and retain the existing file's access bits.
      const auto permissions = fs::exists(destination) ? fs::status(destination).permissions() : fs::perms::owner_read | fs::perms::owner_write;
      fs::permissions(temporary, permissions);
#ifdef _WIN32
      if (fs::exists(destination)) {
        DWORD size = 0;
        GetFileSecurityW(destination.c_str(), DACL_SECURITY_INFORMATION, nullptr, 0, &size);
        std::vector<unsigned char> security(size);
        auto descriptor_security = reinterpret_cast<PSECURITY_DESCRIPTOR>(security.data());
        SECURITY_DESCRIPTOR_CONTROL control {};
        DWORD revision = 0;
        if (size == 0 || !GetFileSecurityW(destination.c_str(), DACL_SECURITY_INFORMATION, descriptor_security, size, &size) || !GetSecurityDescriptorControl(descriptor_security, &control, &revision) || !SetFileSecurityW(temporary.c_str(), DACL_SECURITY_INFORMATION | ((control & SE_DACL_PROTECTED) ? PROTECTED_DACL_SECURITY_INFORMATION : UNPROTECTED_DACL_SECURITY_INFORMATION), descriptor_security)) {
          throw std::runtime_error("Cannot preserve configuration access permissions");
        }
      }
#endif
      std::size_t offset = 0;
      while (offset < contents.size()) {
        const auto count = (std::min) (contents.size() - offset, static_cast<std::size_t>(INT_MAX));
#ifdef _WIN32
        const auto written = _write(descriptor, contents.data() + offset, static_cast<unsigned>(count));
#else
        const auto written = ::write(descriptor, contents.data() + offset, count);
#endif
        if (written < 0 && errno == EINTR) {
          continue;
        }
        if (written <= 0) {
          cleanup();
          return -1;
        }
        offset += static_cast<std::size_t>(written);
      }
#ifdef _WIN32
      const auto flushed = _commit(descriptor) == 0;
#else
      const auto flushed = ::fsync(descriptor) == 0;
#endif
      if (!flushed) {
        cleanup();
        return -1;
      }
#ifdef _WIN32
      const auto target = fs::absolute(destination).make_preferred().wstring();
      const auto bytes = offsetof(FILE_RENAME_INFO, FileName) + (target.size() + 1) * sizeof(wchar_t);
      std::vector<unsigned char> storage(bytes);
      auto info = reinterpret_cast<FILE_RENAME_INFO *>(storage.data());
      info->Flags = FILE_RENAME_FLAG_REPLACE_IF_EXISTS | FILE_RENAME_FLAG_POSIX_SEMANTICS;
      info->RootDirectory = nullptr;
      info->FileNameLength = static_cast<DWORD>(target.size() * sizeof(wchar_t));
      std::memcpy(info->FileName, target.data(), info->FileNameLength);
      // FileRenameInfoEx is absent from some SDK enum declarations even when
      // targeting Windows 10. Detect filesystem support through the API result.
      constexpr auto rename_info_ex = static_cast<FILE_INFO_BY_HANDLE_CLASS>(22);
      auto renamed = SetFileInformationByHandle(handle, rename_info_ex, info, static_cast<DWORD>(bytes));
      if (!renamed && (GetLastError() == ERROR_INVALID_PARAMETER || GetLastError() == ERROR_NOT_SUPPORTED)) {
        info->ReplaceIfExists = TRUE;
        renamed = SetFileInformationByHandle(handle, FileRenameInfo, info, static_cast<DWORD>(bytes));
      }
      if (!renamed) {
        const auto code = GetLastError();
        BOOST_LOG(error) << "Atomic replacement failed for " << path << ": Windows error " << code;
        cleanup();
        return -1;
      }
      close_file();
#else
      if (!close_file()) {
        cleanup();
        return -1;
      }
      fs::rename(temporary, destination);
#endif
      return 0;
    } catch (const std::exception &e) {
      BOOST_LOG(error) << "Cannot replace " << path << ": " << e.what();
      cleanup();
      return -1;
    }
  }
}  // namespace file_handler
