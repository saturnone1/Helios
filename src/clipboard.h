// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
/**
 * @file src/clipboard.h
 * @brief Bounded, text-only desktop clipboard exchange.
 */
#pragma once

// standard includes
#include <cstdint>
#include <functional>
#include <optional>
#include <string>
#include <string_view>
#include <utility>

namespace clipboard {
  constexpr std::size_t MAX_TEXT_BYTES = 1024 * 1024;  ///< Maximum UTF-8 text size in either direction.
  constexpr std::size_t MAX_BODY_BYTES = MAX_TEXT_BYTES * 6 + 1024;  ///< JSON may escape each byte as six characters.

  /** @brief Reject embedded NULs, oversized strings, and malformed UTF-8. @param text Text to validate. */
  inline bool valid_text(std::string_view text) {
    if (text.size() > MAX_TEXT_BYTES || text.find('\0') != std::string_view::npos) {
      return false;
    }
    for (std::size_t i = 0; i < text.size();) {
      const auto first = static_cast<unsigned char>(text[i++]);
      if (first < 0x80) {
        continue;
      }
      unsigned int count;
      std::uint32_t value;
      std::uint32_t minimum;
      if (first >= 0xc2 && first <= 0xdf) {
        count = 1;
        value = first & 0x1f;
        minimum = 0x80;
      } else if (first >= 0xe0 && first <= 0xef) {
        count = 2;
        value = first & 0x0f;
        minimum = 0x800;
      } else if (first >= 0xf0 && first <= 0xf4) {
        count = 3;
        value = first & 0x07;
        minimum = 0x10000;
      } else {
        return false;
      }
      if (text.size() - i < count) {
        return false;
      }
      while (count--) {
        const auto next = static_cast<unsigned char>(text[i++]);
        if ((next & 0xc0) != 0x80) {
          return false;
        }
        value = (value << 6) | (next & 0x3f);
      }
      if (value < minimum || value > 0x10ffff || (value >= 0xd800 && value <= 0xdfff)) {
        return false;
      }
    }
    return true;
  }

  /** @brief Desktop read result; absence of text preserves image/file clipboards. */
  struct desktop_text_t {
    bool accessible = false;  ///< Whether the desktop clipboard could be queried.
    std::optional<std::string> text;  ///< UTF-8 text, or no text format.
  };

  /** @brief Read the current interactive desktop's text clipboard without interpreting other formats. */
  desktop_text_t read_text();
  /** @brief Replace the interactive desktop's clipboard with validated UTF-8 text. @param text Text to copy. */
  bool write_text(std::string_view text);

  /** @brief Result of a conditional clipboard exchange. */
  struct exchange_t {
    int status = 200;  ///< HTTP status, including 409 for a concurrent desktop change.
    std::string version;  ///< Opaque server-lifetime-qualified clipboard revision.
    std::optional<std::string> text;  ///< Current text, or no text format.
  };

  /** @brief Serialize access externally; compare revisions before replacing a desktop clipboard. */
  class state_t {
  public:
    /** @brief Create a revision namespace unique to this server lifetime. @param instance Random server identifier. */
    explicit state_t(std::string instance):
        instance_(std::move(instance)) {}

    /**
     * @brief Read current text, then conditionally apply a client copy if its baseline is still current.
     * @param base Revision last observed by the client, or empty for a read-only request.
     * @param proposed New copied text, or no write request.
     * @param read Desktop clipboard reader.
     * @param write Desktop clipboard writer.
     * @return Current clipboard revision and outcome; failures never update the stored text.
     */
    exchange_t exchange(std::string_view base, const std::optional<std::string> &proposed, const std::function<desktop_text_t()> &read, const std::function<bool(std::string_view)> &write) {
      if (proposed && !valid_text(*proposed)) {
        return {400, version(), {}};
      }
      auto current = read();
      if (!current.accessible || (current.text && !valid_text(*current.text))) {
        return {503, version(), {}};
      }
      if (current.text != text_) {
        text_ = std::move(current.text);
        ++revision_;
      }
      if (proposed) {
        if (base != version()) {
          return {409, version(), text_};
        }
        if (proposed != text_) {
          // Recheck at the write boundary, not only at the initial poll. The
          // Windows desktop transaction also holds the OS clipboard lock here.
          auto latest = read();
          if (!latest.accessible || (latest.text && !valid_text(*latest.text))) {
            return {503, version(), {}};
          }
          if (latest.text != text_) {
            text_ = std::move(latest.text);
            ++revision_;
            return {409, version(), text_};
          }
          if (!write(*proposed)) {
            return {503, version(), {}};
          }
          text_ = proposed;
          ++revision_;
        }
      }
      return {200, version(), text_};
    }

  private:
    /** @brief Build an opaque revision token that cannot collide after a server restart. */
    std::string version() const {
      return instance_ + ":" + std::to_string(revision_);
    }

    std::string instance_;  ///< Server lifetime identifier.
    std::uint64_t revision_ = 0;  ///< Revision incremented only when clipboard text changes.
    std::optional<std::string> text_;  ///< Last observed desktop text.
  };

  /** @brief HTTP-neutral response for the bounded text exchange protocol. */
  struct http_result_t {
    int status;  ///< HTTP outcome, without clipboard contents in error responses.
    std::string body;  ///< Serialized JSON protocol response.
  };

  /**
   * @brief Validate and process one authenticated JSON exchange; serialize state access externally.
   * @param state Server clipboard revision state.
   * @param body JSON request bytes.
   * @param read Desktop clipboard reader.
   * @param write Desktop clipboard writer.
   * @return Bounded JSON response and HTTP status.
   */
  http_result_t exchange_json(state_t &state, std::string_view body, const std::function<desktop_text_t()> &read, const std::function<bool(std::string_view)> &write);

  /** @brief Exchange with the native desktop, holding its OS lock where available. @param state Serialized revision state. @param body Request JSON. */
  http_result_t exchange_desktop_json(state_t &state, std::string_view body);
}  // namespace clipboard
