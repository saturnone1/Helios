/**
 * @file src/network.h
 * @brief Declarations for networking related functions.
 */
#pragma once

// standard includes
#include <cstdint>
#include <optional>
#include <string>
#include <string_view>
#include <tuple>
#include <utility>
#include <vector>

// lib includes
#include <boost/asio.hpp>
#include <enet/enet.h>

// local includes
#include "utility.h"

namespace net {
  constexpr int COMPACT_VIDEO_OFFSET = -5;  ///< First of the six Compact ports forwarded to Moonlight.

  /**
   * @brief Destroy an ENet host allocated by host_create().
   *
   * @param host Host name or address to resolve.
   */
  void free_host(ENetHost *host);

  /**
   * @brief Resolve a standard service offset using the configured port profile and base.
   * @param port Standard service offset relative to the GameStream HTTP port.
   * @return The mapped port number.
   * @examples
   * std::uint16_t mapped_port = net::map_port(1);
   * @examples_end
   * @todo Ensure port is not already in use by another application.
   */
  std::uint16_t map_port(int port);

  /**
   * @brief Owning ENet host pointer released with `enet_host_destroy`.
   */
  using host_t = util::safe_ptr<ENetHost, &free_host>;
  /**
   * @brief Raw ENet peer handle owned by an ENet host.
   */
  using peer_t = ENetPeer *;
  /**
   * @brief Owning ENet packet pointer released with `enet_packet_destroy`.
   */
  using packet_t = util::safe_ptr<ENetPacket, &enet_packet_destroy>;

  /**
   * @brief Enumerates supported net options.
   */
  enum net_e : int {
    PC,  ///< PC
    LAN,  ///< LAN
    WAN  ///< WAN
  };

  /**
   * @brief Enumerates supported af options.
   */
  enum af_e : int {
    IPV4,  ///< IPv4 only
    BOTH  ///< IPv4 and IPv6
  };

  /**
   * @brief Convert configuration text to a network enum value.
   *
   * @param view Boost.Log record view being formatted.
   * @return Value converted from enum string.
   */
  net_e from_enum_string(const std::string_view &view);
  /**
   * @brief Convert a network enum value to configuration text.
   *
   * @param net Network scope to convert or format.
   * @return Value converted to enum string.
   */
  std::string_view to_enum_string(net_e net);

  /**
   * @brief Convert a Boost address family to Sunshine network enum value.
   *
   * @param view Boost.Log record view being formatted.
   * @return Value converted from address.
   */
  net_e from_address(const std::string_view &view);

  /**
   * @brief Create an ENet host with the requested address family.
   *
   * @param af Address family used for socket creation or binding.
   * @param addr Network address to bind, parse, or format.
   * @param port TCP or UDP port number.
   * @return ENet host bound to the requested address and port, or an empty handle on failure.
   */
  host_t host_create(af_e af, ENetAddress &addr, std::uint16_t port);

  /**
   * @brief Fill an ENet address from a host string and port.
   *
   * Numeric IPv4 and IPv6 addresses are converted directly, so wildcard addresses such as `::` work even when the
   * host has no non-loopback address of that family. Host names are resolved through ENet.
   *
   * @param addr ENet address to fill.
   * @param host Numeric address or host name.
   * @param port UDP port number.
   * @return `true` if the address was filled, `false` if the host could not be resolved.
   */
  bool set_enet_address(ENetAddress &addr, const std::string &host, std::uint16_t port);

  /**
   * @brief Convert a config address-family string to the matching enum.
   * @param view The config option value.
   * @return Address-family enum represented by the string.
   */
  af_e af_from_enum_string(const std::string_view &view);

  /**
   * @brief Get the effective address family for listening sockets.
   * @details An IPv4 bind address narrows dual-stack mode to IPv4 so the socket protocol matches the bind endpoint.
   * @param af Configured address family.
   * @return IPv4 for a valid IPv4 bind address in dual-stack mode, or `af` otherwise.
   */
  af_e get_effective_address_family(af_e af);

  /**
   * @brief Get the wildcard binding address for a given address family.
   * @param af Address family.
   * @return Normalized address.
   */
  std::string_view af_to_any_address_string(af_e af);

  /**
   * @brief Get the binding address to use based on config.
   * @param af Address family.
   * @return The configured bind address or wildcard if not configured.
   */
  std::string get_bind_address(af_e af);

  /**
   * @brief Get the configured bind address formatted as a URL host.
   * @details IPv6 addresses are enclosed in brackets. An empty bind address is represented as `localhost`.
   * @return URL host for links to services bound by Sunshine.
   */
  std::string get_bind_address_url_host();

  /**
   * @brief Convert an address to a normalized form.
   * @details Normalization converts IPv4-mapped IPv6 addresses into IPv4 addresses.
   * @param address The address to normalize.
   * @return Normalized address.
   */
  boost::asio::ip::address normalize_address(boost::asio::ip::address address);

  /**
   * @brief Get the given address in normalized string form.
   * @details Normalization converts IPv4-mapped IPv6 addresses into IPv4 addresses.
   * @param address The address to normalize.
   * @return Normalized address in string form.
   */
  std::string addr_to_normalized_string(boost::asio::ip::address address);

  /**
   * @brief Get the given address in a normalized form for the host portion of a URL.
   * @details Normalization converts IPv4-mapped IPv6 addresses into IPv4 addresses.
   * @param address The address to normalize and escape.
   * @return Normalized address in URL-escaped string.
   */
  std::string addr_to_url_escaped_string(boost::asio::ip::address address);

  /**
   * @brief Get the encryption mode for the given remote endpoint address.
   * @param address The address used to look up the desired encryption mode.
   * @return The WAN or LAN encryption mode, based on the provided address.
   */
  int encryption_mode_for_address(boost::asio::ip::address address);

  /**
   * @brief Transport protocol of a required or probed port.
   */
  enum class port_protocol_e {
    TCP,  ///< TCP listening socket.
    UDP  ///< UDP bound socket.
  };

  /**
   * @brief Description of a port Helios requires at startup or during streaming.
   */
  struct port_requirement_t {
    std::string_view service;  ///< Human-readable service name (e.g. "GameStream HTTP").
    port_protocol_e protocol;  ///< Transport protocol (TCP or UDP).
    std::uint16_t port;  ///< Concrete port number to check.
    bool required_at_startup;  ///< True if failure to bind prevents Helios from starting.
  };

  /**
   * @brief Details about a port that could not be bound or is already occupied.
   */
  struct port_conflict_t {
    std::string service;  ///< Human-readable service name.
    port_protocol_e protocol;  ///< Transport protocol (TCP or UDP).
    std::uint16_t port;  ///< Conflicting port number.
    bool required_at_startup;  ///< True if this conflict blocks startup.
    std::string reason;  ///< OS error message or conflict description.
    std::optional<std::uint32_t> owner_pid;  ///< Conflicting process ID if detected.
    std::string owner_name;  ///< Conflicting process executable name if detected.
  };

  /**
   * @brief Result of validating bind configuration and probing required ports.
   */
  struct port_check_result_t {
    std::vector<port_conflict_t> conflicts;  ///< All detected port conflicts.
    bool invalid_bind_address = false;  ///< True if configured bind_address could not be parsed.
    std::string bind_address;  ///< Bind address that was probed.
    std::string bind_address_error;  ///< Parse error message when invalid_bind_address is true.

    /**
     * @brief Check whether any conflict blocks startup.
     * @return True if bind_address is invalid or any required startup port is unavailable.
     */
    bool has_fatal_conflict() const;
  };

  /**
   * @brief Build the standard list of TCP and UDP ports derived from a base port.
   * @param base_port Configured GameStream HTTP base port (default 47989).
   * @return Ordered list of startup TCP and streaming UDP port requirements.
   */
  std::vector<port_requirement_t> required_ports(std::uint16_t base_port);

  /**
   * @brief Probe the requested TCP and UDP ports for conflicts on the target bind address.
   * @param af Configured address family.
   * @param bind_address_str Configured bind address, or empty for wildcard.
   * @param requirements List of ports to validate and probe.
   * @return Aggregated port conflict details, including conflicting process info when available.
   */
  port_check_result_t check_ports(af_e af, std::string_view bind_address_str, const std::vector<port_requirement_t> &requirements);

  /**
   * @brief Format a human-readable diagnostic report for detected port conflicts.
   * @param result Port check result containing conflicts or bind-address errors.
   * @return Multi-line diagnostic summary suitable for logs and user alerts.
   */
  std::string format_port_conflicts(const port_check_result_t &result);

  /**
   * @brief Returns a string for use as the instance name for mDNS.
   * @param hostname The hostname to use for instance name generation.
   * @return Hostname-based instance name or "Helios" if hostname is invalid.
   */
  std::string mdns_instance_name(const std::string_view &hostname);
}  // namespace net
