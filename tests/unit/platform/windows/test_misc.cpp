/**
 * @file tests/unit/platform/windows/test_misc.cpp
 * @brief Tests for Windows thread priority mapping and input desktop synchronization.
 */

// test includes
#include "../../../tests_common.h"

#ifdef _WIN32
  // standard includes
  #include <array>
  #include <thread>
  #include <utility>

  // platform includes
  #include <Windows.h>

  // local includes
  #include <src/platform/common.h>
  #include <src/platform/windows/misc.h>
  #include <src/utility.h>

TEST(WindowsThreadPriorityTest, MapsEveryPriorityAndIgnoresUnknownValues) {
  using enum platf::thread_priority_e;
  const auto thread = GetCurrentThread();
  const auto original_priority = GetThreadPriority(thread);
  ASSERT_NE(original_priority, THREAD_PRIORITY_ERROR_RETURN);
  const auto restore_priority = util::fail_guard([thread, original_priority]() {
    EXPECT_TRUE(SetThreadPriority(thread, original_priority));
  });
  const std::array cases {
    std::pair {low, THREAD_PRIORITY_BELOW_NORMAL},
    std::pair {normal, THREAD_PRIORITY_NORMAL},
    std::pair {high, THREAD_PRIORITY_ABOVE_NORMAL},
    std::pair {critical, THREAD_PRIORITY_HIGHEST},
  };
  for (const auto &[priority, expected] : cases) {
    platf::adjust_thread_priority(priority);
    EXPECT_EQ(GetThreadPriority(thread), expected);
  }
  platf::adjust_thread_priority(static_cast<platf::thread_priority_e>(-1));
  EXPECT_EQ(GetThreadPriority(thread), THREAD_PRIORITY_HIGHEST);
}

TEST(WindowsDisplayContextTest, WorkerSynchronizesToCurrentInputDesktop) {
  bool opened {false};
  bool synchronized {false};
  std::thread worker {[&] {
    const auto input = OpenInputDesktop(0, FALSE, DESKTOP_READOBJECTS);
    if (!input) {
      return;
    }
    opened = true;
    std::array<wchar_t, 256> expected {}, actual {};
    DWORD needed {};
    const bool named = GetUserObjectInformationW(input, UOI_NAME, expected.data(), sizeof(expected), &needed);
    CloseDesktop(input);
    const bool bound = platf::syncThreadDesktop() != nullptr;
    const auto current = GetThreadDesktop(GetCurrentThreadId());
    synchronized = named && bound && GetUserObjectInformationW(current, UOI_NAME, actual.data(), sizeof(actual), &needed) &&
                   std::wstring_view {expected.data()} == std::wstring_view {actual.data()};
  }};
  worker.join();
  if (!opened) {
    GTEST_SKIP() << "No accessible interactive input desktop in this test environment.";
  }
  EXPECT_TRUE(synchronized);
}
#endif
