// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
/**
 * @file tests/unit/test_nvhttp_client_sessions.cpp
 * @brief Exercise client identity and revocation through real TLS connections.
 */

// test includes
#include "../certificate_test_utils.h"
#include "../tests_common.h"

// standard includes
#include <atomic>
#include <filesystem>
#include <fstream>
#include <future>
#include <thread>

// local includes
#include "src/config.h"
#include "src/nvhttp.h"
#include "src/rtsp.h"
#include "src/utility.h"

namespace {
  using tcp = boost::asio::ip::tcp;
  using tls_stream = boost::asio::ssl::stream<tcp::socket>;

  /** @brief Run isolated production HTTPS callbacks without a streaming service. */
  class ClientTlsSessionTest: public BaseTest {
  protected:
    /** @brief Start a loopback server and register two distinct paired identities. */
    void SetUp() override {
      BaseTest::SetUp();
      saved_state = config::nvhttp.file_state;
      saved_fresh = config::sunshine.flags[config::flag::FRESH_STATE];
      config::sunshine.flags[config::flag::FRESH_STATE] = false;
      directory = std::filesystem::path(SUNSHINE_TEST_BIN_DIR) / "tls-client-sessions";
      std::filesystem::create_directories(directory);
      config::nvhttp.file_state = (directory / "state.json").string();
      nvhttp::test_support::reset_client_state();
      rtsp_stream::terminate_sessions();
      const auto host = crypto::gen_creds("test host", 2048);
      std::ofstream(directory / "host.pem") << host.x509;
      std::ofstream(directory / "host.key") << host.pkey;
      first = test_utils::certificates::generate_ca_credentials("first client");
      second = test_utils::certificates::generate_ca_credentials("second client");
      first_uuid = nvhttp::test_support::add_client("first", first.x509, true);
      second_uuid = nvhttp::test_support::add_client("second", second.x509, true);
      server = nvhttp::test_support::make_https_server((directory / "host.pem").string(), (directory / "host.key").string(), scope, true);
      server->io_service = std::make_shared<boost::asio::io_context>();
      server->config.address = "127.0.0.1";
      server->config.port = 0;
      std::promise<unsigned short> ready;
      auto bound_port = ready.get_future();
      server->start([&ready](unsigned short value) {
        ready.set_value(value);
      });
      worker = std::jthread([this] {
        server->io_service->run();
      });
      // start() posts the callback to the reactor. Synchronize with it instead
      // of racing a worker-thread write against connect() reading port zero.
      port = bound_port.get();
    }

    /** @brief Stop the isolated server and restore state paths. */
    void TearDown() override {
      server->stop();
      worker.join();
      server.reset();
      nvhttp::test_support::set_launch_hooks({});
      nvhttp::test_support::set_clipboard_hooks({});
      rtsp_stream::terminate_sessions();
      nvhttp::test_support::reset_client_state();
      config::nvhttp.file_state = saved_state;
      config::sunshine.flags[config::flag::FRESH_STATE] = saved_fresh;
      std::filesystem::remove_all(directory);
      BaseTest::TearDown();
    }

    /** @brief Configure one client TLS context with its own paired certificate. */
    void credentials(boost::asio::ssl::context &context, const crypto::creds_t &creds) {
      context.set_verify_mode(boost::asio::ssl::verify_none);
      context.use_certificate_chain(boost::asio::buffer(creds.x509));
      context.use_private_key(boost::asio::buffer(creds.pkey), boost::asio::ssl::context::pem);
    }

    /** @brief Complete TLS authentication before sending any HTTP request. */
    void connect(tls_stream &stream) {
      stream.lowest_layer().connect({boost::asio::ip::address_v4::loopback(), port});
      stream.handshake(boost::asio::ssl::stream_base::client);
    }

    /**
     * @brief Read a response from a reusable client connection.
     * @param stream Authenticated TLS client.
     * @param target Endpoint and optional query string.
     * @param payload Optional JSON body, selecting POST rather than GET.
     */
    std::string identity(tls_stream &stream, const std::string &target = "/identity?rikey=00112233445566778899aabbccddeeff&rikeyid=1", const std::string &payload = {}) {
      const std::string request = payload.empty() ? "GET " + target + " HTTP/1.1\r\nHost: localhost\r\n\r\n" :
                                                    "POST " + target + " HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: " + std::to_string(payload.size()) + "\r\n\r\n" + payload;
      boost::asio::write(stream, boost::asio::buffer(request));
      boost::asio::streambuf buffer;
      boost::asio::read_until(stream, buffer, "\r\n\r\n");
      std::istream input(&buffer);
      std::string line;
      std::size_t length = 0;
      while (std::getline(input, line) && line != "\r") {
        if (line.starts_with("Content-Length:")) {
          length = std::stoul(line.substr(15));
        }
      }
      if (length == 0) {
        boost::asio::read_until(stream, buffer, "</root>");
        return std::string(std::istreambuf_iterator<char>(input), {});
      }
      if (buffer.size() < length) {
        boost::asio::read(stream, buffer, boost::asio::transfer_exactly(length - buffer.size()));
      }
      std::string body(length, '\0');
      input.read(body.data(), static_cast<std::streamsize>(length));
      return body;
    }

    crypto::creds_t first;  ///< First client's private test credentials.
    crypto::creds_t second;  ///< Second client's private test credentials.
    std::string first_uuid;  ///< First paired record.
    std::string second_uuid;  ///< Second paired record.
    std::unique_ptr<SimpleWeb::ServerBase<nvhttp::SunshineHTTPS>> server;  ///< Isolated HTTPS listener.
    std::shared_ptr<SimpleWeb::ScopeRunner> scope;  ///< Server callback guard.
    std::jthread worker;  ///< Server event loop.
    unsigned short port = 0;  ///< Ephemeral listener port.
    std::filesystem::path directory;  ///< Private test fixture directory.
    std::string saved_state;  ///< Original state file path.
    bool saved_fresh = false;  ///< Original persistence flag.
  };

  TEST_F(ClientTlsSessionTest, InterleavedHandshakesKeepEachLaunchBoundToItsOwnCertificate) {
    boost::asio::io_context io;
    boost::asio::ssl::context first_context(boost::asio::ssl::context::tls_client);
    boost::asio::ssl::context second_context(boost::asio::ssl::context::tls_client);
    credentials(first_context, first);
    credentials(second_context, second);
    tls_stream a(io, first_context);
    tls_stream b(io, second_context);
    connect(a);
    connect(b);
    EXPECT_EQ(identity(a), first.x509 + "first");
    EXPECT_EQ(identity(b), second.x509 + "second");
    EXPECT_EQ(identity(a), first.x509 + "first");
    // Revocation must also reject subsequent requests on an authenticated TLS connection.
    ASSERT_TRUE(nvhttp::set_client_enabled(first_uuid, false));
    EXPECT_EQ(identity(a), "Unauthorized");
    EXPECT_EQ(identity(b), second.x509 + "second");
    a.lowest_layer().close();
    b.lowest_layer().close();
  }

  TEST_F(ClientTlsSessionTest, ClipboardRejectsIdleAndRevokedClientsOnReusableTlsConnection) {
    boost::asio::io_context io;
    boost::asio::ssl::context context(boost::asio::ssl::context::tls_client);
    credentials(context, first);
    tls_stream stream(io, context);
    connect(stream);
    EXPECT_EQ(identity(stream, "/clipboard", R"({"protocol":1})"), "{}");
    ASSERT_TRUE(nvhttp::set_client_enabled(first_uuid, false));
    EXPECT_EQ(identity(stream, "/clipboard", R"({"protocol":1})"), "Unauthorized");
    stream.lowest_layer().close();
  }

  TEST_F(ClientTlsSessionTest, SlowClipboardDoesNotBlockOtherHttpsRequests) {
    boost::asio::io_context io;
    boost::asio::ssl::context context(boost::asio::ssl::context::tls_client);
    credentials(context, first);
    tls_stream clipboard_stream(io, context), control_stream(io, context);
    connect(clipboard_stream);
    connect(control_stream);
    std::promise<void> entered, release;
    auto released = release.get_future().share();
    const bool keyboard = config::input.keyboard;
    config::input.keyboard = true;
    nvhttp::test_support::set_clipboard_hooks({[](auto) {
                                                 return true;
                                               },
                                               [&](auto) {
                                                 entered.set_value();
                                                 released.wait();
                                                 return clipboard::http_result_t {200, "{}"};
                                               }});
    auto clipboard_request = std::async(std::launch::async, [&] {
      return identity(clipboard_stream, "/clipboard", R"({"protocol":1})");
    });
    bool unblocked = false;
    auto cleanup = util::fail_guard([&] {
      if (!unblocked) {
        release.set_value();
      }
      if (clipboard_request.valid()) {
        clipboard_request.wait();
      }
      nvhttp::test_support::set_clipboard_hooks({});
      config::input.keyboard = keyboard;
    });
    ASSERT_EQ(entered.get_future().wait_for(std::chrono::seconds(3)), std::future_status::ready);
    auto control_request = std::async(std::launch::async, [&] {
      return identity(control_stream);
    });
    const bool responsive = control_request.wait_for(std::chrono::seconds(1)) == std::future_status::ready;
    release.set_value();
    unblocked = true;
    EXPECT_TRUE(responsive);
    EXPECT_EQ(clipboard_request.get(), "{}");
    EXPECT_FALSE(control_request.get().empty());
    clipboard_stream.lowest_layer().close();
    control_stream.lowest_layer().close();
  }

  TEST_F(ClientTlsSessionTest, FailedResumeRestoresDisplayAndBusyResumeDoesNotChangeIt) {
    const auto original = config::stream.lan_encryption_mode;
    auto restore = util::fail_guard([&] {
      config::stream.lan_encryption_mode = original;
    });
    std::atomic_int configured {0};
    std::atomic_int reverted {0};
    std::atomic_bool fail_probe {true};
    nvhttp::test_support::set_launch_hooks({
      [] {
        return 42;
      },
      [&] {
        ++configured;
      },
      [&] {
        return fail_probe.load();
      },
      [&] {
        ++reverted;
      },
    });
    boost::asio::io_context io;
    boost::asio::ssl::context context(boost::asio::ssl::context::tls_client);
    credentials(context, first);
    const std::string resume = "/resume?rikey=00112233445566778899aabbccddeeff&rikeyid=1&mode=1280x720x30";
    auto attempt = [&] {
      tls_stream stream(io, context);
      connect(stream);
      auto body = identity(stream, resume);
      stream.lowest_layer().close();
      return body;
    };
    config::stream.lan_encryption_mode = config::ENCRYPTION_MODE_OPPORTUNISTIC;
    EXPECT_NE(attempt().find("status_code=\"503\""), std::string::npos);
    EXPECT_EQ(configured, 1);
    EXPECT_EQ(reverted, 1);
    EXPECT_FALSE(rtsp_stream::launch_session_pending());
    fail_probe = false;
    config::stream.lan_encryption_mode = config::ENCRYPTION_MODE_MANDATORY;
    EXPECT_NE(attempt().find("status_code=\"403\""), std::string::npos);
    EXPECT_EQ(configured, 2);
    EXPECT_EQ(reverted, 2);
    config::stream.lan_encryption_mode = config::ENCRYPTION_MODE_OPPORTUNISTIC;
    EXPECT_NE(attempt().find("status_code=\"200\""), std::string::npos);
    EXPECT_TRUE(rtsp_stream::launch_session_pending());
    EXPECT_EQ(configured, 3);
    EXPECT_EQ(reverted, 2);
    EXPECT_NE(attempt().find("status_code=\"503\""), std::string::npos);
    EXPECT_EQ(configured, 3);
    EXPECT_EQ(reverted, 2);
  }
}  // namespace
