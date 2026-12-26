// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
/**
 * @file tests/unit/test_clipboard.cpp
 * @brief Clipboard validation and concurrent desktop-copy regression coverage.
 */

// test includes
#include "../tests_common.h"

#ifdef __linux__
  // standard includes
  #include <cstdlib>
  #include <fcntl.h>
#endif

// lib includes
#include <nlohmann/json.hpp>
#ifdef __linux__
  #include <boost/asio/io_context.hpp>
  #include <boost/asio/ip/tcp.hpp>
#endif

// local includes
#include "src/clipboard.h"
#ifdef __linux__
  // local includes
  #include "src/boost_process_compat.h"
#endif

namespace {
  /** @brief Use an in-memory desktop to exercise production conditional exchanges. */
  class ClipboardExchangeTest: public BaseTest {
  protected:
    clipboard::state_t state {"first-server"};  ///< Isolated server revision namespace.
    clipboard::desktop_text_t desktop {true, std::string {"initial"}};  ///< Current desktop clipboard.
    bool writable = true;  ///< Simulated clipboard lock contention.
    int writes = 0;  ///< Number of successful desktop writes.

    /** @brief Exchange against the fake desktop. @param base Observed revision. @param text Optional client copy. */
    clipboard::exchange_t exchange(std::string_view base = {}, std::optional<std::string> text = {}) {
      return state.exchange(base, text, [&] {
        return desktop;
      },
                            [&](std::string_view value) {
                              if (!writable) {
                                return false;
                              }
                              desktop.text = std::string {value};
                              ++writes;
                              return true;
                            });
    }
  };

  TEST_F(ClipboardExchangeTest, PollDoesNotOverwriteExistingText) {
    const auto first = exchange();
    EXPECT_EQ(first.status, 200);
    EXPECT_EQ(first.text, "initial");
    EXPECT_EQ(exchange().version, first.version);
    EXPECT_EQ(writes, 0);
  }

  TEST_F(ClipboardExchangeTest, UnicodeAndNewlinesRoundTripWithoutEchoWrites) {
    const auto base = exchange().version;
    const std::string text = "한국어 😀\r\nsecond line\n";
    const auto copied = exchange(base, text);
    EXPECT_EQ(copied.status, 200);
    EXPECT_EQ(copied.text, text);
    EXPECT_NE(copied.version, base);
    EXPECT_EQ(exchange(copied.version, text).version, copied.version);
    EXPECT_EQ(writes, 1);
  }

  TEST_F(ClipboardExchangeTest, ConcurrentDesktopCopyRejectsStaleClientWrite) {
    const auto base = exchange().version;
    desktop.text = "newer host copy";
    const auto conflict = exchange(base, "stale client copy");
    EXPECT_EQ(conflict.status, 409);
    EXPECT_EQ(conflict.text, "newer host copy");
    EXPECT_EQ(writes, 0);
    EXPECT_EQ(exchange(conflict.version, "explicit paste").status, 200);
  }

  TEST_F(ClipboardExchangeTest, FileAndImageClipboardsAreNotTurnedIntoEmptyText) {
    const auto initial = exchange().version;
    desktop.text.reset();
    const auto non_text = exchange();
    EXPECT_FALSE(non_text.text);
    EXPECT_NE(non_text.version, initial);
    EXPECT_EQ(writes, 0);
    EXPECT_EQ(exchange(non_text.version, "new text").status, 200);
  }

  TEST_F(ClipboardExchangeTest, CopyBetweenInitialReadAndWriteIsPreserved) {
    const auto base = exchange().version;
    int reads = 0;
    const auto answer = state.exchange(base, "client proposal", [&] {
      auto snapshot = desktop;
      if (++reads == 1) {
        desktop.text = "newer desktop copy";
      }
      return snapshot;
    },
                                       [&](std::string_view value) {
                                         ++writes;
                                         desktop.text = std::string(value);
                                         return true;
                                       });
    EXPECT_EQ(answer.status, 409);
    EXPECT_EQ(answer.text, "newer desktop copy");
    EXPECT_EQ(desktop.text, "newer desktop copy");
    EXPECT_EQ(writes, 0);
  }

  TEST_F(ClipboardExchangeTest, EmptyTextAndMaximumSizeAreValidCopies) {
    auto base = exchange().version;
    EXPECT_EQ(exchange(base, "").text, "");
    base = exchange().version;
    const std::string maximum(clipboard::MAX_TEXT_BYTES, 'a');
    EXPECT_EQ(exchange(base, maximum).text, maximum);
  }

  TEST_F(ClipboardExchangeTest, InvalidInputDoesNotTouchDesktop) {
    const auto base = exchange().version;
    EXPECT_EQ(exchange(base, std::string(clipboard::MAX_TEXT_BYTES + 1, 'a')).status, 400);
    EXPECT_EQ(exchange(base, std::string("a\0b", 3)).status, 400);
    EXPECT_EQ(exchange(base, std::string("\xed\xa0\x80", 3)).status, 400);
    EXPECT_EQ(writes, 0);
    EXPECT_EQ(exchange().version, base);
  }

  TEST_F(ClipboardExchangeTest, LockedClipboardCanRetryWithoutLosingRevision) {
    const auto base = exchange().version;
    writable = false;
    EXPECT_EQ(exchange(base, "client").status, 503);
    desktop.accessible = false;
    EXPECT_EQ(exchange().status, 503);
    desktop.accessible = true;
    writable = true;
    EXPECT_EQ(exchange(base, "client").status, 200);
  }

  TEST_F(ClipboardExchangeTest, RestartCannotReuseAnOldRevision) {
    const auto old = exchange().version;
    clipboard::state_t restarted {"second-server"};
    const auto answer = restarted.exchange(old, "stale", [&] {
      return desktop;
    },
                                           [](auto) {
                                             return true;
                                           });
    EXPECT_EQ(answer.status, 409);
    EXPECT_NE(answer.version, old);
  }

  TEST(ClipboardText, RejectsMalformedUtf8AndAcceptsAllUnicodeWidths) {
    EXPECT_TRUE(clipboard::valid_text("ASCII é 한국 😀"));
    for (const auto text : {"\xc0\xaf", "\x80", "\xe2\x82", "\xf4\x90\x80\x80", "\xf5\x80\x80\x80", "\xe0\x80\x80", "\xe2\x28\xa1"}) {
      EXPECT_FALSE(clipboard::valid_text(text));
    }
  }

  TEST(ClipboardProtocol, MalformedRequestsNeverAccessTheDesktop) {
    clipboard::state_t state {"test"};
    int reads = 0;
    const auto read = [&] {
      ++reads;
      return clipboard::desktop_text_t {true, "host"};
    };
    const auto write = [](auto) {
      return true;
    };
    for (const auto request : {"{", "[]", "{}", R"({"protocol":2})", R"({"protocol":1,"text":[]})", R"({"protocol":1,"version":5})", R"({"protocol":1,"text":"\u0000"})"}) {
      EXPECT_EQ(clipboard::exchange_json(state, request, read, write).status, 400);
    }
    EXPECT_EQ(clipboard::exchange_json(state, std::string(clipboard::MAX_BODY_BYTES + 1, ' '), read, write).status, 413);
    EXPECT_EQ(reads, 0);
  }

  TEST(ClipboardProtocol, IdlePollsOmitRepeatedTextButWritesAreAcknowledged) {
    clipboard::state_t state {"test"};
    const auto read = [] {
      return clipboard::desktop_text_t {true, "host"};
    };
    const auto write = [](auto) {
      return true;
    };
    const auto first = clipboard::exchange_json(state, R"({"protocol":1})", read, write);
    const auto initial = nlohmann::json::parse(first.body);
    EXPECT_EQ(initial["text"], "host");
    nlohmann::json poll {{"protocol", 1}, {"version", initial["version"]}};
    EXPECT_TRUE(nlohmann::json::parse(clipboard::exchange_json(state, poll.dump(), read, write).body)["text"].is_null());
    poll["text"] = "host";
    const auto answer = clipboard::exchange_json(state, poll.dump(), read, write);
    EXPECT_EQ(answer.status, 200);
    EXPECT_EQ(nlohmann::json::parse(answer.body)["text"], "host");
  }

#ifdef __linux__
  /** @brief Native tests require an explicitly designated disposable X11 display. */
  class ClipboardPlatformTest: public BaseTest {
  protected:
    /** @brief Never inspect a user's live clipboard during the default unit suite. */
    void SetUp() override {
      BaseTest::SetUp();
      const auto isolated = std::getenv("SUNSHINE_TEST_CLIPBOARD_DISPLAY");
      const auto display = std::getenv("DISPLAY");
      const auto kind = std::getenv("XDG_SESSION_TYPE");
      if (!isolated || !display || std::string_view(isolated) != display || !kind || std::string_view(kind) != "x11") {
        GTEST_SKIP() << "Set SUNSHINE_TEST_CLIPBOARD_DISPLAY=$DISPLAY and XDG_SESSION_TYPE=x11 inside a disposable Xvfb session";
      }
    }
  };

  TEST_F(ClipboardPlatformTest, UnicodeEmptyAndLargeTextRoundTripThroughX11) {
    const std::string text = "클립보드 😀\r\nsecond line\n";
    ASSERT_TRUE(clipboard::write_text(text));
    EXPECT_EQ(clipboard::read_text().text, text);
    ASSERT_TRUE(clipboard::write_text(""));
    EXPECT_EQ(clipboard::read_text().text, "");
    const std::string maximum(clipboard::MAX_TEXT_BYTES, 'x');
    ASSERT_TRUE(clipboard::write_text(maximum));
    EXPECT_EQ(clipboard::read_text().text, maximum);
  }

  TEST_F(ClipboardPlatformTest, ClipboardOwnerCannotKeepServerListenerAlive) {
    using boost::asio::ip::tcp;
    boost::asio::io_context context;
    tcp::acceptor listener(context, tcp::endpoint(tcp::v4(), 0));
    const auto endpoint = listener.local_endpoint();
    const int descriptor = listener.native_handle();
    ASSERT_NE(fcntl(descriptor, F_SETFD, fcntl(descriptor, F_GETFD) & ~FD_CLOEXEC), -1);
    ASSERT_TRUE(clipboard::write_text("disposable clipboard owner"));
    listener.close();
    tcp::acceptor replacement(context);
    replacement.open(tcp::v4());
    boost::system::error_code error;
    replacement.bind(endpoint, error);
    EXPECT_FALSE(error) << "Clipboard helper retained the server socket: " << error.message();
  }

  TEST_F(ClipboardPlatformTest, AsciiImagePayloadIsNotMistakenForPlainText) {
    namespace bp = boost::process::v1;
    bp::opstream input;
    bp::child owner("/usr/bin/xclip", "-selection", "clipboard", "-in", "-target", "image/svg+xml", "-silent", bp::std_in<input, bp::std_out> bp::null, bp::std_err > bp::null);
    input << "<svg>this is an image format, not clipboard text</svg>";
    input.flush();
    input.pipe().close();
    owner.wait();
    ASSERT_EQ(owner.exit_code(), 0);
    const auto value = clipboard::read_text();
    EXPECT_TRUE(value.accessible);
    EXPECT_FALSE(value.text);
  }
#endif
}  // namespace
