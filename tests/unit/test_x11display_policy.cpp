// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
/**
 * @file tests/unit/test_x11display_policy.cpp
 * @brief Output selection, rotation and multi-monitor framebuffer regressions.
 */
// test includes
#include "../tests_common.h"

// standard includes
#include <limits>

// local includes
#include "src/platform/linux/x11display_policy.h"

TEST(X11DisplayPolicyTest, SelectsConfiguredOutputAndLegacyIndexRatherThanDefaultScreen) {
  using namespace platf::x11::policy;
  const std::vector<output_t> outputs {{"DP-1", true}, {"HDMI-1", true}, {"DP-2", false}};
  EXPECT_EQ(select_output(outputs, ""), 0);
  EXPECT_EQ(select_output(outputs, "DP-1"), 0);
  EXPECT_EQ(select_output(outputs, "1"), 1);
  EXPECT_FALSE(select_output(outputs, "2"));
  EXPECT_FALSE(select_output(outputs, "unknown"));
  EXPECT_FALSE(select_output(outputs, "999999999999999999999999999"));
  EXPECT_FALSE(select_output({}, ""));
  EXPECT_EQ(select_output({{"DP-1", true}}, ""), 0);
  EXPECT_FALSE(select_output({{"DP-1", false}, {"HDMI-1", true}}, ""));
}

TEST(X11DisplayPolicyTest, ContainsOtherMonitorsAndHandlesPortraitModes) {
  using namespace platf::x11::policy;
  EXPECT_EQ(dimensions(1920, 1080, false), (std::pair<unsigned int, unsigned int> {1920, 1080}));
  EXPECT_EQ(dimensions(1920, 1080, true), (std::pair<unsigned int, unsigned int> {1080, 1920}));
  EXPECT_EQ(framebuffer({{0, 0, 1920, 1080}, {1920, 0, 2560, 1440}}), (std::pair<int, int> {4480, 1440}));
  EXPECT_EQ(framebuffer({{0, 0, 1280, 720}, {1920, 0, 2560, 1440}}), (std::pair<int, int> {4480, 1440}));
  EXPECT_EQ(framebuffer({{0, 0, 1080, 1920}, {1080, 500, 1920, 1080}}), (std::pair<int, int> {3000, 1920}));
  EXPECT_FALSE(framebuffer({{-1, 0, 1920, 1080}}));
  EXPECT_FALSE(framebuffer({{0, 0, 0, 1080}}));
  EXPECT_FALSE(framebuffer({{std::numeric_limits<int>::max(), 0, 1920, 1080}}));
  EXPECT_FALSE(framebuffer({}));
}
