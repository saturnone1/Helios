/**
 * @file tests/unit/test_network.cpp
 * @brief Test src/network.*
 */

// test includes
#include "../tests_common.h"

// standard includes
#include <cstring>

// lib includes
#include <boost/asio/io_context.hpp>
#include <boost/asio/ip/udp.hpp>

// local includes
#include <src/network.h>

namespace {
  /**
   * @brief Copy the leading bytes of a socket address storage into a concrete socket address type.
   *
   * Copying avoids the strict-aliasing violation of reinterpreting the storage in place.
   *
   * @tparam T Concrete socket address type, such as `sockaddr_in` or `sockaddr_in6`.
   * @param storage The socket address storage to copy from.
   * @return A copy of the address as `T`.
   */
  template<typename T>
  T sockaddr_as(const sockaddr_storage &storage) {
    static_assert(sizeof(T) <= sizeof(sockaddr_storage));
    T address {};
    std::memcpy(&address, &storage, sizeof(address));
    return address;
  }
}  // namespace

TEST(NetworkClassificationTest, DeducedNetworkListsPreserveAddressScopes) {
  EXPECT_EQ(net::from_address("127.0.0.1"), net::PC);
  EXPECT_EQ(net::from_address("192.168.1.2"), net::LAN);
  EXPECT_EQ(net::from_address("100.64.0.1"), net::LAN);
  EXPECT_EQ(net::from_address("169.254.1.2"), net::LAN);
  EXPECT_EQ(net::from_address("8.8.8.8"), net::WAN);
  EXPECT_EQ(net::from_address("::1"), net::PC);
  EXPECT_EQ(net::from_address("fc00::1"), net::LAN);
  EXPECT_EQ(net::from_address("fe80::1"), net::LAN);
  EXPECT_EQ(net::from_address("2001:4860:4860::8888"), net::WAN);
}

/**
 * @brief Loopback and documentation addresses retain their classification when mapped to IPv6.
 */
TEST(NetworkClassificationTest, ClassifiesMappedIpv4AddressesWithoutChangingSubsequentLookups) {
  for (const auto *address : {"127.0.0.1", "192.0.2.1", "198.51.100.2", "203.0.113.3"}) {
    const auto expected = net::from_address(address);
    EXPECT_EQ(net::from_address(std::string {"::ffff:"} + address), expected);
    EXPECT_EQ(net::from_address(address), expected);
  }
}

struct MdnsInstanceNameTest: BaseTest, testing::WithParamInterface<std::tuple<std::string, std::string>> {};

TEST_P(MdnsInstanceNameTest, Run) {
  auto [input, expected] = GetParam();
  ASSERT_EQ(net::mdns_instance_name(input), expected);
}

INSTANTIATE_TEST_SUITE_P(
  MdnsInstanceNameTests,
  MdnsInstanceNameTest,
  testing::Values(
    std::make_tuple("shortname-123", "shortname-123"),
    std::make_tuple("space 123", "space-123"),
    std::make_tuple("hostname.domain.test", "hostname"),
    std::make_tuple("&", "Helios"),
    std::make_tuple("", "Helios"),
    std::make_tuple("😁", "Helios"),
    std::make_tuple(std::string(128, 'a'), std::string(63, 'a'))
  )
);

/**
 * @brief Test fixture for bind_address tests with setup/teardown
 */
class BindAddressTest: public BaseTest {
protected:
  std::string original_bind_address;

  void SetUp() override {
    BaseTest::SetUp();
    // Save the original bind_address config
    original_bind_address = config::sunshine.bind_address;
  }

  void TearDown() override {
    // Restore the original bind_address config
    config::sunshine.bind_address = original_bind_address;
    BaseTest::TearDown();
  }
};

/**
 * @brief Test that get_bind_address returns wildcard when bind_address is not configured
 */
TEST_F(BindAddressTest, DefaultBehaviorIPv4) {
  // Clear bind_address to test the default behavior
  config::sunshine.bind_address = "";

  const auto bind_addr = net::get_bind_address(net::af_e::IPV4);
  ASSERT_EQ(bind_addr, "0.0.0.0");
}

/**
 * @brief Test that get_bind_address returns wildcard when bind_address is not configured (IPv6)
 */
TEST_F(BindAddressTest, DefaultBehaviorIPv6) {
  // Clear bind_address to test the default behavior
  config::sunshine.bind_address = "";

  const auto bind_addr = net::get_bind_address(net::af_e::BOTH);
  ASSERT_EQ(bind_addr, "::");
}

/**
 * @brief Test that an empty bind address preserves the configured address family.
 */
TEST_F(BindAddressTest, EmptyAddressPreservesConfiguredFamily) {
  config::sunshine.bind_address = "";

  EXPECT_EQ(net::get_effective_address_family(net::af_e::IPV4), net::af_e::IPV4);
  EXPECT_EQ(net::get_effective_address_family(net::af_e::BOTH), net::af_e::BOTH);
}

/**
 * @brief Test that an explicit IPv4 bind address selects an IPv4 socket.
 */
TEST_F(BindAddressTest, IPv4AddressSelectsIPv4Family) {
  config::sunshine.bind_address = "192.0.2.101";

  EXPECT_EQ(net::get_effective_address_family(net::af_e::IPV4), net::af_e::IPV4);
  EXPECT_EQ(net::get_effective_address_family(net::af_e::BOTH), net::af_e::IPV4);
}

/**
 * @brief Test that an explicit IPv6 bind address does not override the configured family.
 */
TEST_F(BindAddressTest, IPv6AddressPreservesConfiguredFamily) {
  config::sunshine.bind_address = "2001:db8::1";

  EXPECT_EQ(net::get_effective_address_family(net::af_e::IPV4), net::af_e::IPV4);
  EXPECT_EQ(net::get_effective_address_family(net::af_e::BOTH), net::af_e::BOTH);
}

/**
 * @brief Test that invalid bind addresses preserve the configured family for downstream error reporting.
 */
TEST_F(BindAddressTest, InvalidAddressPreservesConfiguredFamily) {
  config::sunshine.bind_address = "not-an-address";

  EXPECT_EQ(net::get_effective_address_family(net::af_e::IPV4), net::af_e::IPV4);
  EXPECT_EQ(net::get_effective_address_family(net::af_e::BOTH), net::af_e::BOTH);
}

/**
 * @brief Test that bind addresses are formatted for use as URL hosts.
 */
TEST_F(BindAddressTest, AddressFormatsAsUrlHost) {
  config::sunshine.bind_address = "";
  EXPECT_EQ(net::get_bind_address_url_host(), "localhost");

  config::sunshine.bind_address = "198.51.100.56";
  EXPECT_EQ(net::get_bind_address_url_host(), "198.51.100.56");

  config::sunshine.bind_address = "2001:db8::1";
  EXPECT_EQ(net::get_bind_address_url_host(), "[2001:db8::1]");

  config::sunshine.bind_address = "not-an-address";
  EXPECT_EQ(net::get_bind_address_url_host(), "not-an-address");
}

/**
 * @brief Test that get_bind_address returns configured IPv4 address
 */
TEST_F(BindAddressTest, ConfiguredIPv4Address) {
  // Set a specific IPv4 address
  config::sunshine.bind_address = "192.168.1.100";  // NOSONAR(cpp:S1313): The test checks the returned address string without binding a socket.

  const auto bind_addr = net::get_bind_address(net::af_e::IPV4);
  ASSERT_EQ(bind_addr, "192.168.1.100");
}

/**
 * @brief Test that get_bind_address returns configured IPv6 address
 */
TEST_F(BindAddressTest, ConfiguredIPv6Address) {
  // Set a specific IPv6 address
  config::sunshine.bind_address = "::1";

  const auto bind_addr = net::get_bind_address(net::af_e::BOTH);
  ASSERT_EQ(bind_addr, "::1");
}

/**
 * @brief Test that get_bind_address returns configured address regardless of address family
 */
TEST_F(BindAddressTest, ConfiguredAddressOverridesFamily) {
  // Set a specific IPv6 address but request IPv4 family
  // The configured address should still be returned
  config::sunshine.bind_address = "2001:db8::1";

  const auto bind_addr = net::get_bind_address(net::af_e::IPV4);
  ASSERT_EQ(bind_addr, "2001:db8::1");
}

/**
 * @brief Test with loopback addresses
 */
TEST_F(BindAddressTest, LoopbackAddresses) {
  // Test IPv4 loopback
  config::sunshine.bind_address = "127.0.0.1";
  const auto bind_addr_v4 = net::get_bind_address(net::af_e::IPV4);
  ASSERT_EQ(bind_addr_v4, "127.0.0.1");

  // Test IPv6 loopback
  config::sunshine.bind_address = "::1";
  const auto bind_addr_v6 = net::get_bind_address(net::af_e::BOTH);
  ASSERT_EQ(bind_addr_v6, "::1");
}

/**
 * @brief Test with link-local addresses
 */
TEST_F(BindAddressTest, LinkLocalAddresses) {
  // Test IPv4 link-local
  config::sunshine.bind_address = "169.254.1.1";  // NOSONAR(cpp:S1313): The test checks the returned IPv4 link-local address without binding a socket.
  const auto bind_addr_v4 = net::get_bind_address(net::af_e::IPV4);
  ASSERT_EQ(bind_addr_v4, "169.254.1.1");

  // Test IPv6 link-local
  config::sunshine.bind_address = "fe80::1";  // NOSONAR(cpp:S1313): The test checks the returned IPv6 link-local address without binding a socket.
  const auto bind_addr_v6 = net::get_bind_address(net::af_e::BOTH);
  ASSERT_EQ(bind_addr_v6, "fe80::1");
}

/**
 * @brief Test that af_to_any_address_string still works correctly
 */
TEST_F(BindAddressTest, WildcardAddressFunction) {
  ASSERT_EQ(net::af_to_any_address_string(net::af_e::IPV4), "0.0.0.0");
  ASSERT_EQ(net::af_to_any_address_string(net::af_e::BOTH), "::");
}

/**
 * @brief Test that host_create binds an ENet host on an available loopback port.
 */
TEST_F(BindAddressTest, HostCreateBindsAvailablePort) {
  config::sunshine.bind_address = "127.0.0.1";

  ENetAddress addr {};
  const auto host = net::host_create(net::af_e::IPV4, addr, 0);

  ASSERT_TRUE(host);
  ASSERT_EQ(host->address.address.ss_family, AF_INET);
  EXPECT_NE(sockaddr_as<sockaddr_in>(host->address.address).sin_port, 0);
}

/**
 * @brief Test that host_create returns an empty handle instead of crashing when the port is in use.
 */
TEST_F(BindAddressTest, HostCreateReturnsEmptyHandleWhenPortIsInUse) {
  config::sunshine.bind_address = "127.0.0.1";

  boost::asio::io_context io_context;
  boost::asio::ip::udp::socket blocker(io_context, boost::asio::ip::udp::endpoint(boost::asio::ip::make_address_v4("127.0.0.1"), 0));
  const auto port = blocker.local_endpoint().port();

  ENetAddress addr {};
  const auto host = net::host_create(net::af_e::IPV4, addr, port);

  EXPECT_FALSE(host);
}

/**
 * @brief Test that set_enet_address converts the IPv6 wildcard without consulting the resolver.
 */
TEST(SetEnetAddressTest, ConvertsIpv6Wildcard) {
  ENetAddress addr {};

  ASSERT_TRUE(net::set_enet_address(addr, "::", 47999));

  ASSERT_EQ(addr.address.ss_family, AF_INET6);
  ASSERT_EQ(addr.addressLength, sizeof(sockaddr_in6));
  const auto sin6 = sockaddr_as<sockaddr_in6>(addr.address);
  EXPECT_EQ(sin6.sin6_port, ENET_HOST_TO_NET_16(47999));
  const auto bytes = boost::asio::ip::make_address_v6("::").to_bytes();
  EXPECT_EQ(std::memcmp(&sin6.sin6_addr, bytes.data(), bytes.size()), 0);
}

/**
 * @brief Test that set_enet_address converts a numeric IPv4 address.
 */
TEST(SetEnetAddressTest, ConvertsIpv4Address) {
  ENetAddress addr {};

  ASSERT_TRUE(net::set_enet_address(addr, "192.0.2.1", 48010));

  ASSERT_EQ(addr.address.ss_family, AF_INET);
  ASSERT_EQ(addr.addressLength, sizeof(sockaddr_in));
  const auto sin = sockaddr_as<sockaddr_in>(addr.address);
  EXPECT_EQ(sin.sin_port, ENET_HOST_TO_NET_16(48010));
  const auto bytes = boost::asio::ip::make_address_v4("192.0.2.1").to_bytes();
  EXPECT_EQ(std::memcmp(&sin.sin_addr, bytes.data(), bytes.size()), 0);
}

/**
 * @brief Test that set_enet_address resolves host names through ENet.
 */
TEST(SetEnetAddressTest, ResolvesHostName) {
  ENetAddress addr {};

  ASSERT_TRUE(net::set_enet_address(addr, "localhost", 47999));

  EXPECT_TRUE(addr.address.ss_family == AF_INET || addr.address.ss_family == AF_INET6);
  EXPECT_GT(addr.addressLength, 0);
}

/**
 * @brief Test that set_enet_address reports host names that cannot be resolved.
 */
TEST(SetEnetAddressTest, RejectsUnresolvableHostName) {
  ENetAddress addr {};

  EXPECT_FALSE(net::set_enet_address(addr, "sunshine-test.invalid", 47999));
}

/**
 * @brief Test that host_create binds the dual-stack wildcard used by address_family = both.
 */
TEST_F(BindAddressTest, HostCreateBindsIpv6Wildcard) {
  config::sunshine.bind_address = "";

  boost::asio::io_context io_context;
  boost::asio::ip::udp::socket probe(io_context);
  boost::system::error_code ec;
  probe.open(boost::asio::ip::udp::v6(), ec);
  if (ec) {
    GTEST_SKIP() << "IPv6 sockets are not available: " << ec.message();
  }

  ENetAddress addr {};
  const auto host = net::host_create(net::af_e::BOTH, addr, 0);

  ASSERT_TRUE(host);
  EXPECT_EQ(host->address.address.ss_family, AF_INET6);
}

/**
 * @brief Test that host_create returns an empty handle when the bind address cannot be resolved.
 */
TEST_F(BindAddressTest, HostCreateReturnsEmptyHandleForUnresolvableAddress) {
  config::sunshine.bind_address = "sunshine-test.invalid";

  ENetAddress addr {};
  const auto host = net::host_create(net::af_e::IPV4, addr, 0);

  EXPECT_FALSE(host);
}

/**
 * @brief Verify required_ports preserves Moonlight/Selene default port offsets.
 */
TEST(PortCheckTest, RequiredPortsMatchDefaultOffsets) {
  const auto ports = net::required_ports(47989);
  ASSERT_EQ(ports.size(), 7U);

  EXPECT_EQ(ports[0].protocol, net::port_protocol_e::TCP);
  EXPECT_EQ(ports[0].port, 47984);
  EXPECT_TRUE(ports[0].required_at_startup);

  EXPECT_EQ(ports[1].protocol, net::port_protocol_e::TCP);
  EXPECT_EQ(ports[1].port, 47989);
  EXPECT_TRUE(ports[1].required_at_startup);

  EXPECT_EQ(ports[2].protocol, net::port_protocol_e::TCP);
  EXPECT_EQ(ports[2].port, 47990);
  EXPECT_TRUE(ports[2].required_at_startup);

  EXPECT_EQ(ports[3].protocol, net::port_protocol_e::TCP);
  EXPECT_EQ(ports[3].port, 48010);
  EXPECT_TRUE(ports[3].required_at_startup);

  EXPECT_EQ(ports[4].protocol, net::port_protocol_e::UDP);
  EXPECT_EQ(ports[4].port, 47998);
  EXPECT_FALSE(ports[4].required_at_startup);

  EXPECT_EQ(ports[5].protocol, net::port_protocol_e::UDP);
  EXPECT_EQ(ports[5].port, 47999);
  EXPECT_FALSE(ports[5].required_at_startup);

  EXPECT_EQ(ports[6].protocol, net::port_protocol_e::UDP);
  EXPECT_EQ(ports[6].port, 48000);
  EXPECT_FALSE(ports[6].required_at_startup);
}

/**
 * @brief Verify check_ports reports an invalid bind address as a fatal conflict.
 */
TEST(PortCheckTest, InvalidBindAddressIsFatal) {
  const auto result = net::check_ports(net::af_e::IPV4, "not-an-ip-address", {});
  EXPECT_TRUE(result.invalid_bind_address);
  EXPECT_TRUE(result.has_fatal_conflict());

  const auto formatted = net::format_port_conflicts(result);
  EXPECT_NE(formatted.find("not-an-ip-address"), std::string::npos);
  EXPECT_NE(formatted.find("bind_address"), std::string::npos);
}

/**
 * @brief Verify check_ports detects occupied TCP and UDP ports and formats diagnostics clearly.
 */
TEST(PortCheckTest, DetectsOccupiedTcpAndUdpPorts) {
  boost::asio::io_context io_context;

  boost::asio::ip::tcp::acceptor occupied_tcp(io_context);
  occupied_tcp.open(boost::asio::ip::tcp::v4());
  occupied_tcp.bind(boost::asio::ip::tcp::endpoint(boost::asio::ip::make_address_v4("127.0.0.1"), 0));
  occupied_tcp.listen(1);
  const auto tcp_port = occupied_tcp.local_endpoint().port();

  boost::asio::ip::udp::socket occupied_udp(io_context);
  occupied_udp.open(boost::asio::ip::udp::v4());
  occupied_udp.bind(boost::asio::ip::udp::endpoint(boost::asio::ip::make_address_v4("127.0.0.1"), 0));
  const auto udp_port = occupied_udp.local_endpoint().port();

  const std::vector<net::port_requirement_t> tcp_reqs {
    {"GameStream HTTP", net::port_protocol_e::TCP, tcp_port, true},
  };
  const auto tcp_result = net::check_ports(net::af_e::IPV4, "127.0.0.1", tcp_reqs);
  EXPECT_TRUE(tcp_result.has_fatal_conflict());
  ASSERT_EQ(tcp_result.conflicts.size(), 1U);
  EXPECT_EQ(tcp_result.conflicts[0].port, tcp_port);
  EXPECT_EQ(tcp_result.conflicts[0].protocol, net::port_protocol_e::TCP);

  const auto tcp_report = net::format_port_conflicts(tcp_result);
  EXPECT_NE(tcp_report.find(std::to_string(tcp_port)), std::string::npos);
  EXPECT_NE(tcp_report.find("GameStream HTTP"), std::string::npos);

  const std::vector<net::port_requirement_t> udp_reqs {
    {"Video UDP", net::port_protocol_e::UDP, udp_port, false},
  };
  const auto udp_result = net::check_ports(net::af_e::IPV4, "127.0.0.1", udp_reqs);
  EXPECT_FALSE(udp_result.has_fatal_conflict());
  ASSERT_EQ(udp_result.conflicts.size(), 1U);
  EXPECT_EQ(udp_result.conflicts[0].port, udp_port);
  EXPECT_EQ(udp_result.conflicts[0].protocol, net::port_protocol_e::UDP);

  const auto udp_report = net::format_port_conflicts(udp_result);
  EXPECT_NE(udp_report.find("Warning:"), std::string::npos);
  EXPECT_NE(udp_report.find(std::to_string(udp_port)), std::string::npos);
}

/**
 * @brief Verify format_port_conflicts highlights a duplicate Helios/Sunshine instance.
 */
TEST(PortCheckTest, FormatsDuplicateInstanceHint) {
  net::port_check_result_t result;
  result.bind_address = "0.0.0.0";
  result.conflicts.push_back(net::port_conflict_t {
    .service = "GameStream HTTP",
    .protocol = net::port_protocol_e::TCP,
    .port = 47989,
    .required_at_startup = true,
    .reason = "Port is already in use by another process",
    .owner_pid = 1234,
    .owner_name = "sunshine.exe",
  });

  const auto report = net::format_port_conflicts(result);
  EXPECT_NE(report.find("sunshine.exe"), std::string::npos);
  EXPECT_NE(report.find("PID 1234"), std::string::npos);
  EXPECT_NE(report.find("Another instance of Helios/Sunshine"), std::string::npos);
}
