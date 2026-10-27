/**
 * @file src/clipboard.cpp
 * @brief Access text clipboards in the interactive Windows or Linux session.
 */

// standard includes
#include <algorithm>
#include <chrono>
#include <cstring>
#include <vector>

// lib includes
#include <nlohmann/json.hpp>

// local includes
#include "clipboard.h"

#ifdef _WIN32
  #include <Windows.h>
#elif defined(__linux__)
  #include <cerrno>
  #include <csignal>
  #include <cstdlib>
  #include <fcntl.h>
  #include <poll.h>
  #include <pthread.h>
  #include <spawn.h>
  #include <sys/wait.h>
  #include <unistd.h>
extern char **environ;
#endif

namespace clipboard {
  http_result_t exchange_json(state_t &state, std::string_view bytes, const std::function<desktop_text_t()> &read, const std::function<bool(std::string_view)> &write) {
    if (bytes.size() > MAX_BODY_BYTES) {
      return {413, "{}"};
    }
    try {
      const auto body = nlohmann::json::parse(bytes);
      if (!body.is_object() || body.value("protocol", 0) != 1 || (body.contains("text") && !body["text"].is_string()) || (body.contains("version") && !body["version"].is_string())) {
        return {400, "{}"};
      }
      std::optional<std::string> text;
      if (body.contains("text")) {
        text = body["text"].get<std::string>();
      }
      if (text && !valid_text(*text)) {
        return {text->size() > MAX_TEXT_BYTES ? 413 : 400, "{}"};
      }
      const auto result = state.exchange(body.value("version", ""), text, read, write);
      nlohmann::json answer {{"protocol", 1}, {"version", result.version}, {"text", nullptr}};
      // Idle polls return only a revision. Writes include an acknowledgement echo.
      if (result.text && (text || result.version != body.value("version", ""))) {
        answer["text"] = *result.text;
      }
      return {result.status, answer.dump()};
    } catch (const nlohmann::json::exception &) {
      return {400, "{}"};
    }
  }

#ifdef _WIN32
  namespace {
    /** @brief Own a clipboard window and release the clipboard on this request thread. */
    struct clipboard_guard_t {
      HWND window = CreateWindowExW(0, L"STATIC", L"Sunshine clipboard", 0, 0, 0, 0, 0, HWND_MESSAGE, nullptr, nullptr, nullptr);  ///< Owner required by EmptyClipboard.
      bool opened = window && OpenClipboard(window);  ///< Clipboard access succeeds only in the interactive session.

      /** @brief Release access and destroy the owner window. */
      ~clipboard_guard_t() {
        if (opened) {
          CloseClipboard();
        }
        if (window) {
          DestroyWindow(window);
        }
      }
    };
  }  // namespace

  desktop_text_t read_text() {
    clipboard_guard_t guard;
    if (!guard.opened) {
      return {};
    }
    if (!IsClipboardFormatAvailable(CF_UNICODETEXT)) {
      return {true, {}};
    }
    const auto handle = GetClipboardData(CF_UNICODETEXT);
    if (!handle) {
      return {};
    }
    const auto capacity = GlobalSize(handle) / sizeof(wchar_t);
    if (capacity == 0 || capacity > MAX_TEXT_BYTES + 1) {
      return {};
    }
    const auto wide = static_cast<const wchar_t *>(GlobalLock(handle));
    if (!wide) {
      return {};
    }
    const auto end = std::find(wide, wide + capacity, L'\0');
    std::string text;
    if (end != wide + capacity) {
      const int length = static_cast<int>(end - wide);
      const int bytes = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, wide, length, nullptr, 0, nullptr, nullptr);
      if (length == 0 || (bytes > 0 && bytes <= MAX_TEXT_BYTES)) {
        text.resize(bytes);
        if (bytes) {
          WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, wide, length, text.data(), bytes, nullptr, nullptr);
        }
        GlobalUnlock(handle);
        return {true, std::move(text)};
      }
    }
    GlobalUnlock(handle);
    return {};
  }

  bool write_text(std::string_view text) {
    if (!valid_text(text)) {
      return false;
    }
    const int count = text.empty() ? 0 : MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text.data(), static_cast<int>(text.size()), nullptr, 0);
    if (!text.empty() && !count) {
      return false;
    }
    const auto memory = GlobalAlloc(GMEM_MOVEABLE, (count + 1) * sizeof(wchar_t));
    if (!memory) {
      return false;
    }
    const auto wide = static_cast<wchar_t *>(GlobalLock(memory));
    if (!wide) {
      GlobalFree(memory);
      return false;
    }
    if (count) {
      MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text.data(), static_cast<int>(text.size()), wide, count);
    }
    wide[count] = L'\0';
    GlobalUnlock(memory);
    clipboard_guard_t guard;
    if (!guard.opened || !EmptyClipboard() || !SetClipboardData(CF_UNICODETEXT, memory)) {
      GlobalFree(memory);
      return false;
    }
    return true;  // Windows owns memory after SetClipboardData succeeds.
  }
#elif defined(__linux__)
  namespace {
    /** @brief Execute a fixed clipboard utility with bounded pipes and no shell. */
    struct tool_result_t {
      int status = -1;  ///< Exit code, or -1 on timeout or a pipe/process failure.
      std::string output;  ///< Bounded clipboard bytes read from stdout.
    };

    /**
     * @brief Run xclip/wl-clipboard with text on stdin and a bounded stdout capture.
     * @param arguments Absolute utility path followed by fixed arguments.
     * @param input Text to send on stdin; clipboard bytes never enter command arguments.
     * @param capture Whether stdout contains clipboard data rather than an owner's diagnostics.
     * @return Utility status and at most MAX_TEXT_BYTES of output.
     */
    tool_result_t run_tool(std::vector<std::string> arguments, std::string_view input, bool capture = true) {
      int in[2], out[2];
      if (pipe2(in, O_CLOEXEC) != 0) {
        return {};
      }
      if (pipe2(out, O_CLOEXEC) != 0) {
        close(in[0]);
        close(in[1]);
        return {};
      }
      posix_spawn_file_actions_t actions;
      posix_spawn_file_actions_init(&actions);
      posix_spawn_file_actions_adddup2(&actions, in[0], STDIN_FILENO);
      if (capture) {
        posix_spawn_file_actions_adddup2(&actions, out[1], STDOUT_FILENO);
      } else {
        posix_spawn_file_actions_addopen(&actions, STDOUT_FILENO, "/dev/null", O_WRONLY, 0);
      }
      posix_spawn_file_actions_addopen(&actions, STDERR_FILENO, "/dev/null", O_WRONLY, 0);
      posix_spawnattr_t attributes;
      posix_spawnattr_init(&attributes);
      posix_spawnattr_setflags(&attributes, POSIX_SPAWN_SETPGROUP);
      posix_spawnattr_setpgroup(&attributes, 0);
      std::vector<char *> argv;
      for (auto &arg : arguments) {
        argv.push_back(arg.data());
      }
      argv.push_back(nullptr);
      pid_t pid = -1;
      const auto error = posix_spawn(&pid, argv[0], &actions, &attributes, argv.data(), environ);
      posix_spawn_file_actions_destroy(&actions);
      posix_spawnattr_destroy(&attributes);
      close(in[0]);
      close(out[1]);
      if (error) {
        close(in[1]);
        close(out[0]);
        return {};
      }
      fcntl(in[1], F_SETFL, O_NONBLOCK);
      fcntl(out[0], F_SETFL, O_NONBLOCK);
      // A dead clipboard owner must not deliver SIGPIPE to the Sunshine process.
      sigset_t blocked, previous;
      sigemptyset(&blocked);
      sigaddset(&blocked, SIGPIPE);
      pthread_sigmask(SIG_BLOCK, &blocked, &previous);
      sigset_t pending;
      sigpending(&pending);
      const bool was_pending = sigismember(&pending, SIGPIPE);
      tool_result_t result;
      std::size_t sent = 0;
      int status = 0;
      bool exited = false, eof = false, failed = false;
      const auto deadline = std::chrono::steady_clock::now() + std::chrono::milliseconds(750);
      while (std::chrono::steady_clock::now() < deadline) {
        if (in[1] >= 0 && sent == input.size()) {
          close(in[1]);
          in[1] = -1;
        }
        pollfd descriptors[2] {{out[0], POLLIN, 0}, {in[1], POLLOUT, 0}};
        poll(descriptors, 2, 10);
        if (in[1] >= 0 && (descriptors[1].revents & (POLLOUT | POLLERR | POLLHUP))) {
          const auto count = write(in[1], input.data() + sent, input.size() - sent);
          if (count > 0) {
            sent += count;
          } else if (count < 0 && errno != EAGAIN && errno != EINTR) {
            failed = true;
            break;
          }
        }
        char buffer[8192];
        const auto count = read(out[0], buffer, sizeof(buffer));
        if (count > 0) {
          if (result.output.size() + count > MAX_TEXT_BYTES) {
            failed = true;
            break;
          }
          result.output.append(buffer, count);
        } else if (count == 0) {
          eof = true;
        } else if (errno != EAGAIN && errno != EINTR) {
          failed = true;
          break;
        }
        if (!exited) {
          exited = waitpid(pid, &status, WNOHANG) == pid;
        }
        if (exited && eof) {
          if (sent == input.size() && WIFEXITED(status)) {
            result.status = WEXITSTATUS(status);
          }
          break;
        }
      }
      if (!exited || failed) {
        kill(-pid, SIGKILL);
        if (!exited) {
          while (waitpid(pid, &status, 0) < 0 && errno == EINTR) {}
        }
      }
      if (in[1] >= 0) {
        close(in[1]);
      }
      close(out[0]);
      if (!sigismember(&previous, SIGPIPE) && !was_pending) {
        timespec immediate {};
        while (sigtimedwait(&blocked, nullptr, &immediate) >= 0) {}
      }
      pthread_sigmask(SIG_SETMASK, &previous, nullptr);
      return result;
    }

    /** @brief Prefer the compositor's native Wayland clipboard over XWayland. */
    bool wayland() {
      const auto session_type = std::getenv("XDG_SESSION_TYPE");
      if (session_type && std::strcmp(session_type, "x11") == 0) {
        return false;
      }
      const auto display = std::getenv("WAYLAND_DISPLAY");
      return display && *display;
    }
  }  // namespace

  desktop_text_t read_text() {
    tool_result_t result;
    if (wayland()) {
      result = run_tool({"/usr/bin/wl-paste", "--no-newline", "--type", "text"}, {});
    } else {
      // Some X11 owners return raw image/file bytes even for a UTF8_STRING
      // request. Check the advertised types before asking for any contents.
      const auto targets = run_tool({"/usr/bin/xclip", "-selection", "clipboard", "-out", "-target", "TARGETS"}, {});
      if (targets.status == 1) {
        return {true, {}};
      }
      if (targets.status != 0) {
        return {};
      }
      const auto lines = "\n" + targets.output + "\n";
      std::string target;
      for (const auto candidate : {"UTF8_STRING", "text/plain;charset=utf-8", "text/plain"}) {
        if (lines.find(std::string("\n") + candidate + "\n") != std::string::npos) {
          target = candidate;
          break;
        }
      }
      if (target.empty()) {
        return {true, {}};
      }
      result = run_tool({"/usr/bin/xclip", "-selection", "clipboard", "-out", "-target", target}, {});
    }
    if (result.status == 0 && valid_text(result.output)) {
      return {true, std::move(result.output)};
    }
    if (result.status == 1) {
      return {true, {}};
    }  // No text selection; preserve non-text formats.
    return {};
  }

  bool write_text(std::string_view text) {
    if (!valid_text(text)) {
      return false;
    }
    auto result = wayland() ? run_tool({"/usr/bin/wl-copy", "--type", "text/plain;charset=utf-8"}, text, false) :
                              run_tool({"/usr/bin/xclip", "-selection", "clipboard", "-in", "-target", "UTF8_STRING", "-silent"}, text, false);
    return result.status == 0;
  }
#else
  desktop_text_t read_text() {
    return {};
  }

  bool write_text(std::string_view) {
    return false;
  }
#endif
}  // namespace clipboard
