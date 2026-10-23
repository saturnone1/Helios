/**
 * @file tests/unit/test_file_handler.cpp
 * @brief Test src/file_handler.*.
 */

// test includes
#include "../tests_common.h"

// standard includes
#include <atomic>
#include <format>
#include <thread>

// local includes
#include <src/file_handler.h>

struct FileHandlerParentDirectoryTest: BaseTest, testing::WithParamInterface<std::tuple<std::string, std::string>> {};

TEST_P(FileHandlerParentDirectoryTest, Run) {
  auto [input, expected] = GetParam();
  EXPECT_EQ(file_handler::get_parent_directory(input), expected);
}

INSTANTIATE_TEST_SUITE_P(
  FileHandlerTests,
  FileHandlerParentDirectoryTest,
  testing::Values(
    std::make_tuple("/path/to/file.txt", "/path/to"),
    std::make_tuple("/path/to/directory", "/path/to"),
    std::make_tuple("/path/to/directory/", "/path/to")
  )
);

struct FileHandlerMakeDirectoryTest: BaseTest, testing::WithParamInterface<std::tuple<std::string, bool, bool>> {};

TEST_P(FileHandlerMakeDirectoryTest, Run) {
  auto [input, expected, remove] = GetParam();
  const std::string test_dir = platf::appdata().string() + "/tests/path/";
  input = test_dir + input;

  EXPECT_EQ(file_handler::make_directory(input), expected);
  EXPECT_TRUE(std::filesystem::exists(input));

  // remove test directory
  if (remove) {
    std::filesystem::remove_all(test_dir);
    EXPECT_FALSE(std::filesystem::exists(test_dir));
  }
}

INSTANTIATE_TEST_SUITE_P(
  FileHandlerTests,
  FileHandlerMakeDirectoryTest,
  testing::Values(
    std::make_tuple("dir_123", true, false),
    std::make_tuple("dir_123", true, true),
    std::make_tuple("dir_123/abc", true, false),
    std::make_tuple("dir_123/abc", true, true)
  )
);

struct FileHandlerTests: BaseTest, testing::WithParamInterface<std::tuple<int, std::string>> {};

INSTANTIATE_TEST_SUITE_P(
  TestFiles,
  FileHandlerTests,
  testing::Values(
    std::make_tuple(0, ""),  // empty file
    std::make_tuple(1, "a"),  // single character
    std::make_tuple(2, "Mr. Blue Sky - Electric Light Orchestra"),  // single line
    std::make_tuple(3, R"(
Morning! Today's forecast calls for blue skies
The sun is shining in the sky
There ain't a cloud in sight
It's stopped raining
Everybody's in the play
And don't you know, it's a beautiful new day
Hey, hey, hey!
Running down the avenue
See how the sun shines brightly in the city
All the streets where once was pity
Mr. Blue Sky is living here today!
Hey, hey, hey!
    )")  // multi-line
  )
);

TEST_P(FileHandlerTests, WriteFileTest) {
  auto [fileNum, content] = GetParam();
  const std::string fileName = std::format("write_file_test_{}.txt", fileNum);
  EXPECT_EQ(file_handler::write_file(fileName.c_str(), content), 0);
}

TEST_P(FileHandlerTests, ReadFileTest) {
  auto [fileNum, content] = GetParam();
  const std::string fileName = std::format("write_file_test_{}.txt", fileNum);
  EXPECT_EQ(file_handler::read_file(fileName.c_str()), content);
}

TEST(FileHandlerTests, ReadMissingFileTest) {
  // read missing file
  EXPECT_EQ(file_handler::read_file("non-existing-file.txt"), "");
}

TEST(FileHandlerTests, AtomicReplacementNeverExposesPartialContents) {
  const auto path = std::filesystem::path(SUNSHINE_TEST_BIN_DIR) / "atomic-settings.conf";
  const auto name = path.string();
  const std::string first(8192, 'a');
  const std::string second(16384, 'b');
  ASSERT_EQ(file_handler::write_file_atomic(name.c_str(), first), 0);
  std::atomic_bool stopped {false};
  std::atomic_bool complete {true};
  std::jthread reader([&] {
    while (!stopped) {
      const auto observed = file_handler::read_file(name.c_str());
      if (observed != first && observed != second) {
        complete = false;
      }
    }
  });
  for (int i = 0; i < 100; ++i) {
    // Windows may refuse replacement while a reader holds a non-delete-sharing handle.
    // A failed replacement must still leave the previous complete file intact.
    file_handler::write_file_atomic(name.c_str(), i % 2 ? first : second);
  }
  stopped = true;
  reader.join();
  EXPECT_TRUE(complete);
  EXPECT_EQ(file_handler::write_file_atomic(name.c_str(), second), 0);
  EXPECT_EQ(file_handler::read_file(name.c_str()), second);
  std::filesystem::remove(path);
}

TEST(FileHandlerTests, AtomicWriteFailurePreservesDestinationAndRemovesTemporaryFiles) {
  const auto directory = std::filesystem::path(SUNSHINE_TEST_BIN_DIR) / "atomic-write-failure";
  std::filesystem::create_directory(directory);
  const auto path = directory.string();
  EXPECT_EQ(file_handler::write_file_atomic(path.c_str(), "replacement"), -1);
  EXPECT_TRUE(std::filesystem::is_directory(directory));
  for (const auto &entry : std::filesystem::directory_iterator(directory.parent_path())) {
    EXPECT_FALSE(entry.path().filename().string().starts_with("atomic-write-failure."));
  }
  std::filesystem::remove(directory);
  const auto missing = (directory / "missing.conf").string();
  EXPECT_EQ(file_handler::write_file_atomic(missing.c_str(), "replacement"), -1);
}
