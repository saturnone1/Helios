// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
/**
 * @file src/platform/linux/x11display_policy.h
 * @brief Portable output selection and framebuffer geometry rules.
 */
#pragma once
#include <algorithm>
#include <charconv>
#include <limits>
#include <optional>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace platf::x11::policy {
  /** @brief Connector metadata without Xlib handles. */
  struct output_t {
    std::string name;  ///< Connector name.
    bool active;  ///< Connected and assigned to a controller.
  };

  /** @brief Resolve a connector or legacy index; empty follows capture's first output. */
  inline std::optional<std::size_t> select_output(const std::vector<output_t> &outputs, std::string_view selected) {
    if (!selected.empty()) {
      std::size_t index = 0;
      const auto parsed = std::from_chars(selected.data(), selected.data() + selected.size(), index);
      if (parsed.ec == std::errc {} && parsed.ptr == selected.data() + selected.size()) {
        return index < outputs.size() && outputs[index].active ? std::optional {index} : std::nullopt;
      }
      for (std::size_t i = 0; i < outputs.size(); ++i) {
        if (outputs[i].active && outputs[i].name == selected) {
          return i;
        }
      }
      return std::nullopt;
    }
    return !outputs.empty() && outputs.front().active ? std::optional<std::size_t> {0} : std::nullopt;
  }

  /** @brief Bounds of an active controller after rotation. */
  struct rectangle_t {
    int x;  ///< Horizontal position.
    int y;  ///< Vertical position.
    int width;  ///< Rotated width.
    int height;  ///< Rotated height.
  };

  /** @brief Contain every active monitor without moving the other outputs. */
  inline std::optional<std::pair<int, int>> framebuffer(const std::vector<rectangle_t> &rectangles) {
    long long width = 0, height = 0;
    for (const auto &rect : rectangles) {
      if (rect.x < 0 || rect.y < 0 || rect.width <= 0 || rect.height <= 0) {
        return std::nullopt;
      }
      width = std::max(width, static_cast<long long>(rect.x) + rect.width);
      height = std::max(height, static_cast<long long>(rect.y) + rect.height);
    }
    if (!width || !height || width > std::numeric_limits<int>::max() || height > std::numeric_limits<int>::max()) {
      return std::nullopt;
    }
    return std::pair {static_cast<int>(width), static_cast<int>(height)};
  }

  /** @brief Convert a physical mode to visible dimensions after rotation. */
  inline std::pair<unsigned int, unsigned int> dimensions(unsigned int width, unsigned int height, bool quarter_turn) {
    return quarter_turn ? std::pair {height, width} : std::pair {width, height};
  }
}  // namespace platf::x11::policy
