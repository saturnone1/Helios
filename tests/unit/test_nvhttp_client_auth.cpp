/**
 * @file tests/unit/test_nvhttp_client_auth.cpp
 * @brief Test exact paired-client certificate authorization and persistence.
 */

// test includes
#include "../certificate_test_utils.h"
#include "../tests_common.h"

// standard includes
#include <atomic>
#include <filesystem>
#include <thread>
#include <type_traits>
#include <vector>

// lib includes
#include <boost/property_tree/json_parser.hpp>

// local includes
#include <src/config.h>
#include <src/file_handler.h>
#include <src/httpcommon.h>
#include <src/nvhttp.h>
#include <src/rtsp.h>
#include <src/utility.h>

namespace fs = std::filesystem;

static_assert(std::is_same_v<decltype(&nvhttp::pin), bool (*)(std::string_view, const std::string &, std::string)>);

/**
 * @brief Isolate paired-client authorization tests from the user's Sunshine state.
 */
class ClientAuthorizationTest: public BaseTest {
protected:
  /**
   * @brief Redirect persisted client state to the test build directory.
   */
  void SetUp() override {
    BaseTest::SetUp();
    original_state_file = config::nvhttp.file_state;
    original_fresh_state = config::sunshine.flags[config::flag::FRESH_STATE];
    state_file = fs::path {SUNSHINE_TEST_BIN_DIR} / "client_authorization_state.json";

    config::nvhttp.file_state = state_file.string();
    config::sunshine.flags[config::flag::FRESH_STATE] = false;
    nvhttp::test_support::reset_client_state();
    rtsp_stream::terminate_sessions();

    std::error_code remove_error;
    fs::remove(state_file, remove_error);
  }

  /**
   * @brief Remove test state and restore the caller's configuration.
   */
  void TearDown() override {
    rtsp_stream::terminate_sessions();
    nvhttp::test_support::reset_client_state();
    std::error_code remove_error;
    fs::remove(state_file, remove_error);

    config::nvhttp.file_state = original_state_file;
    config::sunshine.flags[config::flag::FRESH_STATE] = original_fresh_state;
    BaseTest::TearDown();
  }

private:
  fs::path state_file;  ///< Task-specific persisted state fixture.
  std::string original_state_file;  ///< State-file setting restored after each test.
  bool original_fresh_state;  ///< Fresh-state flag restored after each test.
};

TEST_F(ClientAuthorizationTest, CanonicalIdentityFailsClosedAndTracksEnableState) {
  const auto paired_credentials = test_utils::certificates::generate_ca_credentials();
  const auto crlf_certificate = test_utils::certificates::to_crlf_pem(paired_credentials.x509);
  const auto unknown_credentials = crypto::gen_creds("Sunshine Unknown Client", 2048);
  const auto uuid = nvhttp::test_support::add_client("paired", crlf_certificate, true);

  EXPECT_TRUE(nvhttp::test_support::add_client("invalid", "not a certificate", true).empty());
  ASSERT_FALSE(uuid.empty());
  EXPECT_EQ(nvhttp::get_cert_by_uuid(uuid), paired_credentials.x509);
  EXPECT_TRUE(nvhttp::test_support::authorize_client_certificate(paired_credentials.x509));
  EXPECT_TRUE(nvhttp::test_support::authorize_client_certificate(crlf_certificate));
  EXPECT_FALSE(nvhttp::test_support::authorize_client_certificate(unknown_credentials.x509));
  EXPECT_FALSE(nvhttp::test_support::authorize_client_certificate("not a certificate"));

  ASSERT_TRUE(nvhttp::set_client_enabled(uuid, false));
  EXPECT_FALSE(nvhttp::test_support::authorize_client_certificate(paired_credentials.x509));
  ASSERT_TRUE(nvhttp::set_client_enabled(uuid, true));
  EXPECT_TRUE(nvhttp::test_support::authorize_client_certificate(paired_credentials.x509));
}

TEST_F(ClientAuthorizationTest, DerivedLeafDoesNotInheritPairedAuthorization) {
  const auto paired_credentials = test_utils::certificates::generate_ca_credentials();
  const auto derived_credentials = test_utils::certificates::generate_derived_leaf(paired_credentials);
  const auto uuid = nvhttp::test_support::add_client("paired issuer", paired_credentials.x509, true);

  ASSERT_FALSE(uuid.empty());
  EXPECT_TRUE(nvhttp::test_support::authorize_client_certificate(paired_credentials.x509));
  EXPECT_FALSE(nvhttp::test_support::authorize_client_certificate(derived_credentials.x509));

  ASSERT_TRUE(nvhttp::set_client_enabled(uuid, false));
  EXPECT_FALSE(nvhttp::test_support::authorize_client_certificate(paired_credentials.x509));
  EXPECT_FALSE(nvhttp::test_support::authorize_client_certificate(derived_credentials.x509));
}

TEST_F(ClientAuthorizationTest, MultipleClientsPersistAndUnpairIndependently) {
  const auto enabled_credentials = test_utils::certificates::generate_ca_credentials("Sunshine Enabled Client");
  const auto disabled_credentials = crypto::gen_creds("Sunshine Disabled Client", 2048);
  const auto expired_credentials = test_utils::certificates::expire_credentials(
    test_utils::certificates::generate_ca_credentials("Sunshine Expired Client")
  );

  const auto enabled_uuid = nvhttp::test_support::add_client("enabled", enabled_credentials.x509, true);
  const auto disabled_uuid = nvhttp::test_support::add_client("disabled", disabled_credentials.x509, false);
  const auto expired_uuid = nvhttp::test_support::add_client("expired", expired_credentials.x509, true);
  ASSERT_FALSE(enabled_uuid.empty());
  ASSERT_FALSE(disabled_uuid.empty());
  ASSERT_FALSE(expired_uuid.empty());
  EXPECT_EQ(nvhttp::get_all_clients().size(), 3);

  EXPECT_TRUE(nvhttp::test_support::authorize_client_certificate(enabled_credentials.x509));
  EXPECT_FALSE(nvhttp::test_support::authorize_client_certificate(disabled_credentials.x509));
  EXPECT_TRUE(nvhttp::test_support::authorize_client_certificate(expired_credentials.x509));

  nvhttp::test_support::reset_client_state();
  EXPECT_FALSE(nvhttp::test_support::authorize_client_certificate(enabled_credentials.x509));
  nvhttp::test_support::reload_client_state();

  EXPECT_TRUE(nvhttp::test_support::authorize_client_certificate(enabled_credentials.x509));
  EXPECT_FALSE(nvhttp::test_support::authorize_client_certificate(disabled_credentials.x509));
  EXPECT_TRUE(nvhttp::test_support::authorize_client_certificate(expired_credentials.x509));

  ASSERT_TRUE(nvhttp::set_client_enabled(disabled_uuid, true));
  EXPECT_TRUE(nvhttp::test_support::authorize_client_certificate(disabled_credentials.x509));
  ASSERT_TRUE(nvhttp::unpair_client(enabled_uuid));
  EXPECT_FALSE(nvhttp::test_support::authorize_client_certificate(enabled_credentials.x509));

  nvhttp::erase_all_clients();
  nvhttp::test_support::reset_client_state();
  nvhttp::test_support::reload_client_state();
  EXPECT_FALSE(nvhttp::test_support::authorize_client_certificate(disabled_credentials.x509));
  EXPECT_FALSE(nvhttp::test_support::authorize_client_certificate(expired_credentials.x509));
}

TEST_F(ClientAuthorizationTest, ClientListReportsCertificateFingerprints) {
  const auto first_credentials = test_utils::certificates::generate_ca_credentials("Sunshine First Client");
  const auto second_credentials = crypto::gen_creds("Sunshine Second Client", 2048);
  ASSERT_FALSE(nvhttp::test_support::add_client("first", first_credentials.x509, true).empty());
  ASSERT_FALSE(nvhttp::test_support::add_client("second", second_credentials.x509, false).empty());

  const auto clients = nvhttp::get_all_clients();
  ASSERT_EQ(clients.size(), 2);
  for (const auto &client : clients) {
    const auto &credentials = client.at("name") == "first" ? first_credentials : second_credentials;
    EXPECT_EQ(client.at("fingerprint"), crypto::fingerprint256(credentials.x509));
  }
  EXPECT_NE(clients[0].at("fingerprint"), clients[1].at("fingerprint"));
}

TEST_F(ClientAuthorizationTest, DuplicateCertificateIdentityFailsClosed) {
  const auto credentials = test_utils::certificates::generate_ca_credentials();
  const auto uuid = nvhttp::test_support::add_client("first", credentials.x509, true);
  ASSERT_FALSE(uuid.empty());
  EXPECT_FALSE(nvhttp::test_support::duplicate_client("missing"));
  ASSERT_TRUE(nvhttp::test_support::duplicate_client(uuid));

  EXPECT_FALSE(nvhttp::test_support::authorize_client_certificate(credentials.x509));
}

TEST_F(ClientAuthorizationTest, RePairingReplacesDuplicateCertificateIdentity) {
  const auto paired_credentials = test_utils::certificates::generate_ca_credentials();
  const auto other_credentials = test_utils::certificates::generate_ca_credentials("Sunshine Other Client");
  const auto original_uuid = nvhttp::test_support::add_client("original", paired_credentials.x509, true);
  const auto other_uuid = nvhttp::test_support::add_client("other", other_credentials.x509, true);
  ASSERT_FALSE(original_uuid.empty());
  ASSERT_FALSE(other_uuid.empty());
  ASSERT_TRUE(nvhttp::test_support::duplicate_client(original_uuid));
  ASSERT_EQ(nvhttp::get_all_clients().size(), 3);
  EXPECT_FALSE(nvhttp::test_support::authorize_client_certificate(paired_credentials.x509));

  const auto repaired_uuid = nvhttp::test_support::add_client(
    "repaired",
    test_utils::certificates::to_crlf_pem(paired_credentials.x509),
    true
  );

  ASSERT_FALSE(repaired_uuid.empty());
  EXPECT_NE(repaired_uuid, original_uuid);
  EXPECT_EQ(nvhttp::get_all_clients().size(), 2);
  EXPECT_EQ(nvhttp::get_cert_by_uuid(repaired_uuid), paired_credentials.x509);
  EXPECT_TRUE(nvhttp::test_support::authorize_client_certificate(paired_credentials.x509));
  EXPECT_TRUE(nvhttp::test_support::authorize_client_certificate(other_credentials.x509));

  nvhttp::test_support::reset_client_state();
  nvhttp::test_support::reload_client_state();
  EXPECT_EQ(nvhttp::get_all_clients().size(), 2);
  EXPECT_TRUE(nvhttp::test_support::authorize_client_certificate(paired_credentials.x509));
  EXPECT_TRUE(nvhttp::test_support::authorize_client_certificate(other_credentials.x509));
}

TEST_F(ClientAuthorizationTest, ConcurrentStateChangesRemainConsistent) {
  const auto credentials = test_utils::certificates::generate_ca_credentials();
  const auto uuid = nvhttp::test_support::add_client("concurrent", credentials.x509, true);
  ASSERT_FALSE(uuid.empty());

  std::atomic_bool operations_succeeded {true};
  std::mutex error_mutex;
  std::string persistence_error;
  std::vector<std::jthread> workers;
  for (std::size_t worker = 0; worker < 4; ++worker) {
    workers.emplace_back([&operations_succeeded, &error_mutex, &persistence_error, uuid, certificate = credentials.x509, worker]() {
      for (std::size_t iteration = 0; iteration < 8; ++iteration) {
        try {
          if (!nvhttp::set_client_enabled(uuid, (worker + iteration) % 2 == 0)) {
            operations_succeeded = false;
          }
          static_cast<void>(nvhttp::test_support::authorize_client_certificate(certificate));
        } catch (const std::exception &e) {
          operations_succeeded = false;
          std::lock_guard lock {error_mutex};
          persistence_error = e.what();
        }
      }
    });
  }
  workers.clear();

  EXPECT_TRUE(operations_succeeded) << persistence_error;
  ASSERT_TRUE(nvhttp::set_client_enabled(uuid, false));
  EXPECT_FALSE(nvhttp::test_support::authorize_client_certificate(credentials.x509));
}

TEST_F(ClientAuthorizationTest, CredentialsAndPairingTransactionsPreserveEachOther) {
  const auto credentials = test_utils::certificates::generate_ca_credentials();
  const auto uuid = nvhttp::test_support::add_client("concurrent-credentials", credentials.x509, true);
  ASSERT_FALSE(uuid.empty());
  std::atomic_bool succeeded {true};
  std::jthread passwords([&]() {
    for (int iteration = 0; iteration < 50; ++iteration) {
      if (http::save_user_creds(config::nvhttp.file_state, "test-user", std::to_string(iteration)) != 0) {
        succeeded = false;
      }
    }
  });
  std::jthread pairing([&]() {
    try {
      for (int iteration = 0; iteration < 50; ++iteration) {
        if (!nvhttp::set_client_enabled(uuid, iteration % 2 == 0)) {
          succeeded = false;
        }
      }
    } catch (...) {
      succeeded = false;
    }
  });
  passwords.join();
  pairing.join();
  EXPECT_TRUE(succeeded);
  boost::property_tree::ptree persisted;
  boost::property_tree::read_json(config::nvhttp.file_state, persisted);
  EXPECT_EQ(persisted.get<std::string>("username"), "test-user");
  EXPECT_EQ(persisted.get<std::string>("password"), util::hex(crypto::hash("49" + persisted.get<std::string>("salt"))).to_string());
  ASSERT_EQ(persisted.get_child("root.named_devices").size(), 1U);
  EXPECT_FALSE(persisted.get_child("root.named_devices").front().second.get<bool>("enabled"));
  nvhttp::test_support::reload_client_state();
  EXPECT_FALSE(nvhttp::is_client_authorized(credentials.x509));
}

TEST_F(ClientAuthorizationTest, FailedPersistenceDoesNotChangeClientAuthorization) {
  const auto credentials = test_utils::certificates::generate_ca_credentials();
  const auto uuid = nvhttp::test_support::add_client("retained", credentials.x509, true);
  ASSERT_FALSE(uuid.empty());
  const auto saved_path = config::nvhttp.file_state;
  config::nvhttp.file_state = (fs::path(saved_path) / "missing" / "state.json").string();
  EXPECT_THROW(nvhttp::set_client_enabled(uuid, false), std::exception);
  EXPECT_TRUE(nvhttp::is_client_authorized(credentials.x509));
  EXPECT_THROW(nvhttp::unpair_client(uuid), std::exception);
  EXPECT_TRUE(nvhttp::is_client_authorized(credentials.x509));
  EXPECT_THROW(nvhttp::erase_all_clients(), std::exception);
  EXPECT_TRUE(nvhttp::is_client_authorized(credentials.x509));
  EXPECT_TRUE(nvhttp::test_support::add_client("unsaved", crypto::gen_creds("unsaved", 2048).x509, true).empty());
  EXPECT_EQ(nvhttp::get_all_clients().size(), 1U);
  config::nvhttp.file_state = saved_path;
  nvhttp::test_support::reload_client_state();
  EXPECT_TRUE(nvhttp::is_client_authorized(credentials.x509));
}

TEST_F(ClientAuthorizationTest, RevocationCancelsOnlyTheMatchingPendingConnection) {
  const auto first = test_utils::certificates::generate_ca_credentials("first");
  const auto second = test_utils::certificates::generate_ca_credentials("second");
  const auto first_uuid = nvhttp::test_support::add_client("first", first.x509, true);
  const auto second_uuid = nvhttp::test_support::add_client("second", second.x509, true);
  auto pending = std::make_shared<rtsp_stream::launch_session_t>();
  pending->id = 70;
  pending->client_cert = first.x509;
  ASSERT_TRUE(rtsp_stream::launch_session_raise(pending));
  EXPECT_TRUE(nvhttp::unpair_client(second_uuid));
  EXPECT_TRUE(rtsp_stream::launch_session_pending());
  EXPECT_TRUE(nvhttp::set_client_enabled(first_uuid, false));
  EXPECT_FALSE(rtsp_stream::launch_session_pending());
  EXPECT_TRUE(nvhttp::set_client_enabled(first_uuid, true));
  ASSERT_TRUE(rtsp_stream::launch_session_raise(pending));
  EXPECT_TRUE(nvhttp::unpair_client(first_uuid));
  EXPECT_FALSE(rtsp_stream::launch_session_pending());
}

TEST_F(ClientAuthorizationTest, OverlappingHandshakesReportBusyAndKeepTheOriginalSession) {
  auto first = std::make_shared<rtsp_stream::launch_session_t>();
  first->id = 80;
  first->client_cert = "original";
  auto second = std::make_shared<rtsp_stream::launch_session_t>();
  second->id = 81;
  second->client_cert = "overlapping";
  ASSERT_TRUE(rtsp_stream::launch_session_raise(first));
  EXPECT_FALSE(rtsp_stream::launch_session_raise(second));
  rtsp_stream::terminate_sessions_by_cert(second->client_cert);
  EXPECT_TRUE(rtsp_stream::launch_session_pending());
  rtsp_stream::launch_session_clear(second->id);
  EXPECT_TRUE(rtsp_stream::launch_session_pending());
  rtsp_stream::launch_session_clear(first->id);
  EXPECT_FALSE(rtsp_stream::launch_session_pending());
  ASSERT_TRUE(rtsp_stream::launch_session_raise(second));
  rtsp_stream::terminate_sessions();
  EXPECT_FALSE(rtsp_stream::launch_session_pending());
}
