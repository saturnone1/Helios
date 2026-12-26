// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
/**
 * @file src/session_host_policy.h
 * @brief Shared, portable session hosting preferences read by native service adapters.
 */
#pragma once

#include <charconv>
#include <istream>
#include <stdexcept>
#include <string>
#include <string_view>

namespace session_host {
  /** @brief Preferences independent of installation paths, account IDs or VM vendors. */
  struct policy_t {
    bool prelogin = true;  ///< Allow streaming before a user signs in.
    int poll_ms = 250;  ///< Active-session observation interval.
    int retry_ms = 5000;  ///< Backoff after an unexpectedly exited worker.
    int stop_ms = 8000;  ///< Grace period before forcing an old Linux worker to stop.
    std::string seat;  ///< Empty selects the installation's automatic seat.
  };

  /** @brief Remove whitespace from both ends of a configuration token. */
  inline std::string_view trim(std::string_view value) {
    const auto first = value.find_first_not_of(" \t\r\n");
    return first == value.npos ? std::string_view {} : value.substr(first, value.find_last_not_of(" \t\r\n") - first + 1);
  }

  /** @brief Parse a bounded integer, rejecting truncated or fractional values. */
  inline int integer(std::string_view value, int minimum, int maximum) {
    int result = 0;
    const auto parsed = std::from_chars(value.data(), value.data() + value.size(), result);
    if (parsed.ec != std::errc {} || parsed.ptr != value.data() + value.size() || result < minimum || result > maximum) {
      throw std::invalid_argument("Invalid session hosting interval");
    }
    return result;
  }

  /** @brief Read session preferences from a normal Sunshine configuration stream. */
  inline policy_t read(std::istream &input) {
    if (!input.good()) {
      throw std::runtime_error("Cannot read session hosting preferences");
    }
    policy_t result;
    std::string line;
    while (std::getline(input, line)) {
      const auto content = trim(std::string_view(line).substr(0, line.find('#')));
      const auto separator = content.find('=');
      if (separator == content.npos) {
        continue;
      }
      const auto key = trim(content.substr(0, separator));
      const auto value = trim(content.substr(separator + 1));
      if (key == "session_host_prelogin") {
        if (value != "enabled" && value != "disabled") {
          throw std::invalid_argument("Invalid sign-in screen hosting option");
        }
        result.prelogin = value == "enabled";
      } else if (key == "session_host_poll_ms") {
        result.poll_ms = integer(value, 200, 5000);
      } else if (key == "session_host_retry_ms") {
        result.retry_ms = integer(value, 250, 60000);
      } else if (key == "session_host_stop_ms") {
        result.stop_ms = integer(value, 100, 60000);
      } else if (key == "session_host_seat") {
        if (value.size() > 64 || value.find_first_not_of("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_-") != value.npos) {
          throw std::invalid_argument("Invalid local seat identifier");
        }
        result.seat = value;
      }
    }
    if (input.bad() || (input.fail() && !input.eof())) {
      throw std::runtime_error("Incomplete session hosting preferences");
    }
    return result;
  }

  /** @brief Retain the last complete policy across transient configuration read failures. */
  class policy_cache_t {
  public:
    /** @brief Start with prelogin disabled until a valid configuration has been read. */
    policy_cache_t() {
      last_valid.prelogin = false;
    }

    /**
     * @brief Read a complete policy, preserving the previous value on any read or validation error.
     * @param input Configuration stream opened by the service adapter.
     * @return Last successfully read policy, or the safe startup policy.
     */
    policy_t update(std::istream &input) {
      try {
        last_valid = read(input);
      } catch (const std::exception &) {
        // Unreadable and invalid files must never implicitly enable prelogin.
      }
      return last_valid;
    }

  private:
    policy_t last_valid;  ///< Last complete configuration snapshot.
  };
}  // namespace session_host
