// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
/**
 * @file tests/unit/test_session_host_policy.cpp
 * @brief Validate the portable settings shared by session hosting services.
 */
// test includes
#include "../tests_common.h"

// standard includes
#include <sstream>

// local includes
#include "src/session_host_policy.h"

TEST(SessionHostPolicyTest, DefaultsAndExplicitPreferences) {
  std::istringstream empty;
  const auto defaults = session_host::read(empty);
  EXPECT_TRUE(defaults.prelogin);
  EXPECT_EQ(defaults.poll_ms, 250);
  EXPECT_EQ(defaults.retry_ms, 5000);
  EXPECT_EQ(defaults.stop_ms, 8000);
  EXPECT_TRUE(defaults.seat.empty());
  std::istringstream explicit_values("# comment\n\nignored\n other = value\n session_host_prelogin = disabled # comment\r\n session_host_poll_ms = 1000\nsession_host_retry_ms=2000\nsession_host_seat=seat-other\n");
  const auto explicit_policy = session_host::read(explicit_values);
  EXPECT_FALSE(explicit_policy.prelogin);
  EXPECT_EQ(explicit_policy.poll_ms, 1000);
  EXPECT_EQ(explicit_policy.retry_ms, 2000);
  EXPECT_EQ(explicit_policy.seat, "seat-other");
  std::istringstream stop("session_host_stop_ms=1500\n");
  EXPECT_EQ(session_host::read(stop).stop_ms, 1500);
  std::istringstream invalid_stop("session_host_stop_ms=99\n");
  EXPECT_THROW(session_host::read(invalid_stop), std::invalid_argument);
}

TEST(SessionHostPolicyTest, RejectsUnreadableAndFailedStreamsWithoutChangingDefaults) {
  std::istringstream unopened;
  unopened.setstate(std::ios::failbit);
  EXPECT_THROW(session_host::read(unopened), std::runtime_error);
  std::istringstream failed("session_host_prelogin=disabled\n");
  failed.setstate(std::ios::badbit);
  EXPECT_THROW(session_host::read(failed), std::runtime_error);
}

TEST(SessionHostPolicyTest, ReadFailureRetainsTheLastCompletePolicyAndFailsClosedAtStartup) {
  session_host::policy_cache_t cache;
  std::istringstream unavailable;
  unavailable.setstate(std::ios::failbit);
  EXPECT_FALSE(cache.update(unavailable).prelogin);
  std::istringstream valid("session_host_prelogin=disabled\nsession_host_poll_ms=1000\n");
  EXPECT_EQ(cache.update(valid).poll_ms, 1000);
  EXPECT_FALSE(cache.update(unavailable).prelogin);
  std::istringstream invalid("session_host_prelogin=enabled\nsession_host_poll_ms=invalid\n");
  const auto retained = cache.update(invalid);
  EXPECT_FALSE(retained.prelogin);
  EXPECT_EQ(retained.poll_ms, 1000);
  std::istringstream enabled("session_host_prelogin=enabled\n");
  EXPECT_TRUE(cache.update(enabled).prelogin);
  EXPECT_TRUE(cache.update(unavailable).prelogin);
}

TEST(SessionHostPolicyTest, RejectsInvalidValuesAndAcceptsBounds) {
  for (const auto *value : {"session_host_prelogin=1", "session_host_poll_ms=199", "session_host_poll_ms=5001", "session_host_retry_ms=249", "session_host_retry_ms=60001", "session_host_poll_ms=250.5", "session_host_poll_ms=250x", "session_host_poll_ms=", "session_host_seat=../seat", "session_host_seat=seat zero"}) {
    std::istringstream input(value);
    EXPECT_THROW(session_host::read(input), std::invalid_argument) << value;
  }
  std::istringstream long_seat("session_host_seat=" + std::string(65, 'a'));
  EXPECT_THROW(session_host::read(long_seat), std::invalid_argument);
  std::istringstream bounds("session_host_prelogin=enabled\nsession_host_poll_ms=200\nsession_host_retry_ms=60000\nsession_host_seat=\n");
  const auto policy = session_host::read(bounds);
  EXPECT_TRUE(policy.prelogin);
  EXPECT_EQ(policy.poll_ms, 200);
  EXPECT_EQ(policy.retry_ms, 60000);
  EXPECT_TRUE(policy.seat.empty());
}
