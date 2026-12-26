// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
/**
 * @file src/platform/linux/x11display.h
 * @brief Resolution control for an opt-in X11 screen.
 */
#pragma once
#include <string>

namespace platf::x11 {
  /**
   * @brief Select an advertised XRandR screen size, retaining the original mode for restoration.
   * @param width Requested pixel width.
   * @param height Requested pixel height.
   * @param output Configured connector or legacy index; empty follows capture's first output.
   * @return True when the screen already matches or the requested mode was applied.
   */
  bool set_resolution(unsigned int width, unsigned int height, const std::string &output = {});

  /**
   * @brief Restore the screen size, rotation and refresh rate saved before the first change.
   * @return True when restoration succeeded or no change is pending.
   */
  bool restore_resolution();
}  // namespace platf::x11
