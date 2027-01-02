/**
 * @file src/network.cpp
 * @brief Definitions for networking related functions.
 */
// standard includes
#include <algorithm>
#include <cctype>
#include <filesystem>
#include <format>
#include <sstream>

// local includes
#include "config.h"
#include "confighttp.h"
#include "logging.h"
#include "network.h"
#include "nvhttp.h"
#include "rtsp.h"
#include "stream.h"
#include "utility.h"

#ifdef _WIN32
  #include <iphlpapi.h>
#endif

using namespace std::literals;

namespace ip = boost::asio::ip;

namespace net {
  /**
   * @brief IPv4 loopback networks used for local-client classification.
   */
  std::vector pc_ips_v4 {
    ip::make_network_v4("127.0.0.0/8"sv),
  };
  /**
   * @brief IPv4 private and link-local networks used for LAN classification.
   */
  std::vector lan_ips_v4 {
    ip::make_network_v4("192.168.0.0/16"sv),  // NOSONAR(cpp:S1313): RFC 1918 range used to classify LAN clients.
    ip::make_network_v4("172.16.0.0/12"sv),  // NOSONAR(cpp:S1313): RFC 1918 range used to classify LAN clients.
    ip::make_network_v4("10.0.0.0/8"sv),  // NOSONAR(cpp:S1313): RFC 1918 range used to classify LAN clients.
    ip::make_network_v4("100.64.0.0/10"sv),  // NOSONAR(cpp:S1313): RFC 6598 shared address range used to classify LAN clients.
    ip::make_network_v4("169.254.0.0/16"sv),  // NOSONAR(cpp:S1313): RFC 3927 link-local range used to classify LAN clients.
  };

  /**
   * @brief IPv6 loopback networks used for local-client classification.
   */
  std::vector pc_ips_v6 {
    ip::make_network_v6("::1/128"sv),
  };
  /**
   * @brief IPv6 private and link-local networks used for LAN classification.
   */
  std::vector lan_ips_v6 {
    ip::make_network_v6("fc00::/7"sv),
    ip::make_network_v6("fe80::/64"sv),
  };

  /**
   * @brief Convert configuration text to a network enum value.
   */
  net_e from_enum_string(const std::string_view &view) {
    if (view == "wan") {
      return WAN;
    }
    if (view == "lan") {
      return LAN;
    }

    return PC;
  }

  /**
   * @brief Classify an address using the configured loopback and LAN ranges without modifying them.
   */
  net_e from_address(const std::string_view &view) {
    if (auto addr = normalize_address(ip::make_address(view)); addr.is_v6()) {
      for (const auto &range : pc_ips_v6) {
        if (range.hosts().find(addr.to_v6()) != range.hosts().end()) {
          return PC;
        }
      }

      for (const auto &range : lan_ips_v6) {
        if (range.hosts().find(addr.to_v6()) != range.hosts().end()) {
          return LAN;
        }
      }
    } else {
      for (const auto &range : pc_ips_v4) {
        if (range.hosts().find(addr.to_v4()) != range.hosts().end()) {
          return PC;
        }
      }

      for (const auto &range : lan_ips_v4) {
        if (range.hosts().find(addr.to_v4()) != range.hosts().end()) {
          return LAN;
        }
      }
    }

    return WAN;
  }

  /**
   * @brief Convert a network enum value to configuration text.
   */
  std::string_view to_enum_string(net_e net) {
    switch (net) {
      case PC:
        return "pc"sv;
      case LAN:
        return "lan"sv;
      case WAN:
        return "wan"sv;
    }

    // avoid warning
    return "wan"sv;
  }

  af_e af_from_enum_string(const std::string_view &view) {
    if (view == "ipv4") {
      return IPV4;
    }
    if (view == "both") {
      return BOTH;
    }

    // avoid warning
    return BOTH;
  }

  af_e get_effective_address_family(const af_e af) {
    if (af != BOTH || config::sunshine.bind_address.empty()) {
      return af;
    }

    boost::system::error_code ec;
    const auto bind_address = ip::make_address(config::sunshine.bind_address, ec);
    return !ec && bind_address.is_v4() ? IPV4 : af;
  }

  std::string_view af_to_any_address_string(const af_e af) {
    switch (af) {
      case IPV4:
        return "0.0.0.0"sv;
      case BOTH:
        return "::"sv;
    }

    // avoid warning
    return "::"sv;
  }

  std::string get_bind_address(const af_e af) {
    // If bind_address is configured, use it
    if (!config::sunshine.bind_address.empty()) {
      return config::sunshine.bind_address;
    }

    // Otherwise use the wildcard address for the given address family
    return std::string(af_to_any_address_string(af));
  }

  boost::asio::ip::address normalize_address(boost::asio::ip::address address) {
    // Convert IPv6-mapped IPv4 addresses into regular IPv4 addresses
    if (address.is_v6()) {
      auto v6 = address.to_v6();
      if (v6.is_v4_mapped()) {
        return boost::asio::ip::make_address_v4(boost::asio::ip::v4_mapped, v6);
      }
    }

    return address;
  }

  std::string addr_to_normalized_string(boost::asio::ip::address address) {
    return normalize_address(address).to_string();
  }

  std::string addr_to_url_escaped_string(boost::asio::ip::address address) {
    address = normalize_address(address);
    if (address.is_v6()) {
      std::stringstream ss;
      ss << '[' << address.to_string() << ']';
      return ss.str();
    } else {
      return address.to_string();
    }
  }

  std::string get_bind_address_url_host() {
    if (config::sunshine.bind_address.empty()) {
      return "localhost";
    }

    boost::system::error_code ec;
    const auto bind_address = ip::make_address(config::sunshine.bind_address, ec);
    return ec ? config::sunshine.bind_address : addr_to_url_escaped_string(bind_address);
  }

  int encryption_mode_for_address(boost::asio::ip::address address) {
    auto nettype = net::from_address(address.to_string());
    if (nettype == net::net_e::PC || nettype == net::net_e::LAN) {
      return config::stream.lan_encryption_mode;
    } else {
      return config::stream.wan_encryption_mode;
    }
  }

  bool set_enet_address(ENetAddress &addr, const std::string &host, std::uint16_t port) {
    boost::system::error_code ec;
    const auto address = ip::make_address(host, ec);
    if (ec) {
      // Not a numeric address, so resolve the host name through ENet
      return enet_address_set_host(&addr, host.c_str()) == 0 && enet_address_set_port(&addr, port) == 0;
    }

    // Numeric addresses are converted directly because ENet's resolver uses AI_ADDRCONFIG,
    // which rejects IPv6 addresses such as "::" on hosts without a non-loopback IPv6 address.
    ip::udp::endpoint endpoint {address, port};
    return enet_address_set_address(&addr, endpoint.data(), static_cast<socklen_t>(endpoint.size())) == 0;
  }

  /**
   * @brief Create an ENet host with the requested address family.
   */
  host_t host_create(af_e af, ENetAddress &addr, std::uint16_t port) {
    static std::once_flag enet_init_flag;
    std::call_once(enet_init_flag, []() {
      enet_initialize();
    });

    af = get_effective_address_family(af);
    const auto bind_addr = net::get_bind_address(af);
    if (!set_enet_address(addr, bind_addr, port)) {
      BOOST_LOG(error) << "Failed to resolve ENet bind address ["sv << bind_addr << ']';
      return host_t {};
    }

    // Maximum of 128 clients, which should be enough for anyone
    auto host = host_t {enet_host_create(af == IPV4 ? AF_INET : AF_INET6, &addr, 128, 0, 0, 0)};
    if (!host) {
      BOOST_LOG(error) << "Failed to create ENet host on ["sv << bind_addr << "]:"sv << port;
      return host;
    }

    // Enable opportunistic QoS tagging (automatically disables if the network appears to drop tagged packets)
    enet_socket_set_option(host->socket, ENET_SOCKOPT_QOS, 1);

    return host;
  }

  /**
   * @brief Destroy an ENet host allocated by host_create().
   */
  void free_host(ENetHost *host) {
    std::for_each(host->peers, host->peers + host->peerCount, [](ENetPeer &peer_ref) {
      ENetPeer *peer = &peer_ref;

      if (peer) {
        enet_peer_disconnect_now(peer, 0);
      }
    });

    enet_host_destroy(host);
  }

  std::uint16_t map_port(int port) {
    // Keep listeners, UPnP, launch/resume URLs and RTSP SETUP replies on the same ports.
    // Compact puts UDP and TCP in adjacent groups, leaving HTTP and the private Web UI unchanged.
    if (config::sunshine.port_profile == "compact"sv) {
      switch (port) {
        case stream::VIDEO_STREAM_PORT:
          port = COMPACT_VIDEO_OFFSET;
          break;
        case stream::CONTROL_PORT:
          port = -4;
          break;
        case stream::AUDIO_STREAM_PORT:
          port = -3;
          break;
        case rtsp_stream::RTSP_SETUP_PORT:
          port = -2;
          break;
        case nvhttp::PORT_HTTPS:
          port = -1;
          break;
        default:
          break;
      }
    }

    const int mapped_port = config::sunshine.port + port;
    if (mapped_port < 1024 || mapped_port > 65535) {
      BOOST_LOG(warning) << "Port out of range: "sv << mapped_port;
    }

    return static_cast<std::uint16_t>(mapped_port);
  }

  namespace {
    /**
     * @brief Information about an OS process holding a conflicting socket.
     */
    struct port_owner_t {
      std::uint32_t pid = 0;  ///< Process identifier.
      std::string name;  ///< Executable file name if accessible.
    };

#ifdef _WIN32
    /**
     * @brief Resolve the executable filename for a Windows process ID.
     * @param pid Process ID to query.
     * @return UTF-8 executable basename, or empty string if inaccessible.
     */
    std::string process_name_from_pid(std::uint32_t pid) {
      if (pid == 0) {
        return "System Idle Process";
      }
      if (pid == 4) {
        return "System";
      }

      HANDLE process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
      if (!process) {
        return {};
      }
      auto close_guard = util::fail_guard([process]() {
        CloseHandle(process);
      });

      std::wstring path_buf(1024, L'\0');
      DWORD size = static_cast<DWORD>(path_buf.size());
      if (!QueryFullProcessImageNameW(process, 0, path_buf.data(), &size) || size == 0) {
        return {};
      }
      path_buf.resize(size);
      return std::filesystem::path(path_buf).filename().string();
    }

    /**
     * @brief Check whether two IPv4 addresses conflict on the same port.
     * @param requested Requested bind address.
     * @param existing Existing bound address from Windows IP Helper table.
     * @return True when either address is wildcard or both match.
     */
    bool ipv4_addresses_conflict(const ip::address &requested, DWORD existing_addr_nbo) {
      const auto existing = ip::address_v4(ntohl(existing_addr_nbo));
      if (existing.is_unspecified()) {
        return true;
      }
      if (requested.is_unspecified()) {
        return true;
      }
      const auto norm = normalize_address(requested);
      return norm.is_v4() && norm.to_v4() == existing;
    }

    /**
     * @brief Check whether two IPv6 addresses conflict on the same port.
     * @param requested Requested bind address.
     * @param existing_bytes Raw 16-byte IPv6 address from Windows IP Helper table.
     * @return True when either address is wildcard or both match.
     */
    bool ipv6_addresses_conflict(const ip::address &requested, const UCHAR (&existing_bytes)[16]) {
      ip::address_v6::bytes_type bytes {};
      std::copy(std::begin(existing_bytes), std::end(existing_bytes), bytes.begin());
      const auto existing = ip::address_v6(bytes);
      if (existing.is_unspecified()) {
        return true;
      }
      if (requested.is_unspecified()) {
        return true;
      }
      return requested.is_v6() && requested.to_v6() == existing;
    }

    /**
     * @brief Look up an existing Windows process listening on a TCP port.
     * @param af Effective address family being bound.
     * @param requested_addr Target bind address.
     * @param port Target TCP port number.
     * @return Owner process metadata if another process is listening on a conflicting endpoint.
     */
    std::optional<port_owner_t> find_windows_tcp_owner(af_e af, const ip::address &requested_addr, std::uint16_t port) {
      const DWORD self_pid = GetCurrentProcessId();
      const DWORD port_nbo = htons(port);

      auto query_v4 = [&]() -> std::optional<port_owner_t> {
        ULONG size = 0;
        if (GetExtendedTcpTable(nullptr, &size, FALSE, AF_INET, TCP_TABLE_OWNER_PID_LISTENER, 0) != ERROR_INSUFFICIENT_BUFFER) {
          return std::nullopt;
        }
        std::vector<BYTE> buffer(size);
        if (GetExtendedTcpTable(buffer.data(), &size, FALSE, AF_INET, TCP_TABLE_OWNER_PID_LISTENER, 0) != NO_ERROR) {
          return std::nullopt;
        }
        const auto *table = reinterpret_cast<const MIB_TCPTABLE_OWNER_PID *>(buffer.data());
        for (DWORD i = 0; i < table->dwNumEntries; ++i) {
          const auto &row = table->table[i];
          if (static_cast<WORD>(row.dwLocalPort) == port_nbo &&
              row.dwOwningPid != self_pid &&
              ipv4_addresses_conflict(requested_addr, row.dwLocalAddr)) {
            return port_owner_t {row.dwOwningPid, process_name_from_pid(row.dwOwningPid)};
          }
        }
        return std::nullopt;
      };

      auto query_v6 = [&]() -> std::optional<port_owner_t> {
        ULONG size = 0;
        if (GetExtendedTcpTable(nullptr, &size, FALSE, AF_INET6, TCP_TABLE_OWNER_PID_LISTENER, 0) != ERROR_INSUFFICIENT_BUFFER) {
          return std::nullopt;
        }
        std::vector<BYTE> buffer(size);
        if (GetExtendedTcpTable(buffer.data(), &size, FALSE, AF_INET6, TCP_TABLE_OWNER_PID_LISTENER, 0) != NO_ERROR) {
          return std::nullopt;
        }
        const auto *table = reinterpret_cast<const MIB_TCP6TABLE_OWNER_PID *>(buffer.data());
        for (DWORD i = 0; i < table->dwNumEntries; ++i) {
          const auto &row = table->table[i];
          if (static_cast<WORD>(row.dwLocalPort) == port_nbo &&
              row.dwOwningPid != self_pid &&
              ipv6_addresses_conflict(requested_addr, row.ucLocalAddr)) {
            return port_owner_t {row.dwOwningPid, process_name_from_pid(row.dwOwningPid)};
          }
        }
        return std::nullopt;
      };

      if (af == IPV4 || requested_addr.is_v4()) {
        return query_v4();
      }
      if (auto owner = query_v6()) {
        return owner;
      }
      // Dual-stack wildcard "::" also conflicts with IPv4 listeners on the same port.
      if (requested_addr.is_unspecified()) {
        return query_v4();
      }
      return std::nullopt;
    }

    /**
     * @brief Look up an existing Windows process bound to a UDP port.
     * @param af Effective address family being bound.
     * @param requested_addr Target bind address.
     * @param port Target UDP port number.
     * @return Owner process metadata if another process holds a conflicting UDP socket.
     */
    std::optional<port_owner_t> find_windows_udp_owner(af_e af, const ip::address &requested_addr, std::uint16_t port) {
      const DWORD self_pid = GetCurrentProcessId();
      const DWORD port_nbo = htons(port);

      auto query_v4 = [&]() -> std::optional<port_owner_t> {
        ULONG size = 0;
        if (GetExtendedUdpTable(nullptr, &size, FALSE, AF_INET, UDP_TABLE_OWNER_PID, 0) != ERROR_INSUFFICIENT_BUFFER) {
          return std::nullopt;
        }
        std::vector<BYTE> buffer(size);
        if (GetExtendedUdpTable(buffer.data(), &size, FALSE, AF_INET, UDP_TABLE_OWNER_PID, 0) != NO_ERROR) {
          return std::nullopt;
        }
        const auto *table = reinterpret_cast<const MIB_UDPTABLE_OWNER_PID *>(buffer.data());
        for (DWORD i = 0; i < table->dwNumEntries; ++i) {
          const auto &row = table->table[i];
          if (static_cast<WORD>(row.dwLocalPort) == port_nbo &&
              row.dwOwningPid != self_pid &&
              ipv4_addresses_conflict(requested_addr, row.dwLocalAddr)) {
            return port_owner_t {row.dwOwningPid, process_name_from_pid(row.dwOwningPid)};
          }
        }
        return std::nullopt;
      };

      auto query_v6 = [&]() -> std::optional<port_owner_t> {
        ULONG size = 0;
        if (GetExtendedUdpTable(nullptr, &size, FALSE, AF_INET6, UDP_TABLE_OWNER_PID, 0) != ERROR_INSUFFICIENT_BUFFER) {
          return std::nullopt;
        }
        std::vector<BYTE> buffer(size);
        if (GetExtendedUdpTable(buffer.data(), &size, FALSE, AF_INET6, UDP_TABLE_OWNER_PID, 0) != NO_ERROR) {
          return std::nullopt;
        }
        const auto *table = reinterpret_cast<const MIB_UDP6TABLE_OWNER_PID *>(buffer.data());
        for (DWORD i = 0; i < table->dwNumEntries; ++i) {
          const auto &row = table->table[i];
          if (static_cast<WORD>(row.dwLocalPort) == port_nbo &&
              row.dwOwningPid != self_pid &&
              ipv6_addresses_conflict(requested_addr, row.ucLocalAddr)) {
            return port_owner_t {row.dwOwningPid, process_name_from_pid(row.dwOwningPid)};
          }
        }
        return std::nullopt;
      };

      if (af == IPV4 || requested_addr.is_v4()) {
        return query_v4();
      }
      if (auto owner = query_v6()) {
        return owner;
      }
      if (requested_addr.is_unspecified()) {
        return query_v4();
      }
      return std::nullopt;
    }
#endif

    /**
     * @brief Check whether a process executable name looks like Helios or Sunshine.
     * @param name Executable basename.
     * @return True if name matches sunshine or helios (case-insensitive).
     */
    bool is_helios_or_sunshine_process(std::string_view name) {
      std::string lower;
      lower.reserve(name.size());
      for (const unsigned char ch : name) {
        lower.push_back(static_cast<char>(std::tolower(ch)));
      }
      return lower == "sunshine.exe" || lower == "sunshine" || lower == "helios.exe" || lower == "helios";
    }
  }  // namespace

  bool port_check_result_t::has_fatal_conflict() const {
    if (invalid_bind_address) {
      return true;
    }
    return std::any_of(conflicts.begin(), conflicts.end(), [](const port_conflict_t &conflict) {
      return conflict.required_at_startup;
    });
  }

  std::vector<port_requirement_t> required_ports(const std::uint16_t base_port) {
    auto offset_port = [base_port](const int offset) {
      return static_cast<std::uint16_t>(static_cast<int>(base_port) + offset);
    };

    return {
      {"GameStream HTTPS"sv, port_protocol_e::TCP, offset_port(nvhttp::PORT_HTTPS), true},
      {"GameStream HTTP"sv, port_protocol_e::TCP, offset_port(nvhttp::PORT_HTTP), true},
      {"Web UI HTTPS"sv, port_protocol_e::TCP, offset_port(confighttp::PORT_HTTPS), true},
      {"RTSP"sv, port_protocol_e::TCP, offset_port(rtsp_stream::RTSP_SETUP_PORT), true},
      {"Video UDP"sv, port_protocol_e::UDP, offset_port(stream::VIDEO_STREAM_PORT), false},
      {"Control UDP"sv, port_protocol_e::UDP, offset_port(stream::CONTROL_PORT), false},
      {"Audio UDP"sv, port_protocol_e::UDP, offset_port(stream::AUDIO_STREAM_PORT), false},
    };
  }

  port_check_result_t check_ports(af_e af, std::string_view bind_address_str, const std::vector<port_requirement_t> &requirements) {
    port_check_result_t result;

    if (bind_address_str.empty()) {
      result.bind_address = std::string(af_to_any_address_string(af));
    } else {
      result.bind_address = std::string(bind_address_str);
    }

    boost::system::error_code addr_ec;
    const auto bind_addr = ip::make_address(result.bind_address, addr_ec);
    if (addr_ec) {
      result.invalid_bind_address = true;
      result.bind_address_error = addr_ec.message();
      return result;
    }

    if (af == BOTH && bind_addr.is_v4()) {
      af = IPV4;
    }

    boost::asio::io_context io_context;

    for (const auto &req : requirements) {
      std::optional<port_owner_t> owner;
#ifdef _WIN32
      owner = req.protocol == port_protocol_e::TCP ?
                find_windows_tcp_owner(af, bind_addr, req.port) :
                find_windows_udp_owner(af, bind_addr, req.port);
#endif

      boost::system::error_code ec;
      if (req.protocol == port_protocol_e::TCP) {
        ip::tcp::acceptor acceptor(io_context);
        const auto protocol = bind_addr.is_v4() ? ip::tcp::v4() : ip::tcp::v6();
        acceptor.open(protocol, ec);
        if (!ec) {
          if (protocol == ip::tcp::v6() && af == BOTH && bind_addr.is_unspecified()) {
            boost::system::error_code v6only_ec;
            acceptor.set_option(ip::v6_only(false), v6only_ec);
          }
#ifndef _WIN32
          acceptor.set_option(boost::asio::socket_base::reuse_address(true), ec);
#endif
        }
        if (!ec) {
          acceptor.bind(ip::tcp::endpoint(bind_addr, req.port), ec);
        }
        if (!ec) {
          acceptor.listen(1, ec);
        }
        boost::system::error_code close_ec;
        acceptor.close(close_ec);
      } else {
        ip::udp::socket socket(io_context);
        const auto protocol = bind_addr.is_v4() ? ip::udp::v4() : ip::udp::v6();
        socket.open(protocol, ec);
        if (!ec) {
          if (protocol == ip::udp::v6() && af == BOTH && bind_addr.is_unspecified()) {
            boost::system::error_code v6only_ec;
            socket.set_option(ip::v6_only(false), v6only_ec);
          }
          socket.bind(ip::udp::endpoint(bind_addr, req.port), ec);
        }
        boost::system::error_code close_ec;
        socket.close(close_ec);
      }

      if (ec || owner.has_value()) {
        port_conflict_t conflict;
        conflict.service = std::string(req.service);
        conflict.protocol = req.protocol;
        conflict.port = req.port;
        conflict.required_at_startup = req.required_at_startup;
        conflict.reason = ec ? ec.message() : "Port is already in use by another process";
        if (owner) {
          conflict.owner_pid = owner->pid;
          conflict.owner_name = owner->name;
        }
        result.conflicts.push_back(std::move(conflict));
      }
    }

    return result;
  }

  std::string format_port_conflicts(const port_check_result_t &result) {
    std::ostringstream out;

    if (result.invalid_bind_address) {
      out << "Helios cannot start because the configured bind_address [" << result.bind_address
          << "] is invalid: " << result.bind_address_error << '\n'
          << "Update 'bind_address' in sunshine.conf (or leave it empty to bind on all interfaces).";
      return out.str();
    }

    const bool has_fatal = result.has_fatal_conflict();
    if (has_fatal) {
      out << "Helios cannot start because required network ports on [" << result.bind_address << "] are already in use or unavailable:\n";
    } else {
      out << "Warning: Some Helios streaming ports on [" << result.bind_address << "] are already in use:\n";
    }

    bool duplicate_instance_detected = false;
    for (const auto &conflict : result.conflicts) {
      const char *proto = conflict.protocol == port_protocol_e::TCP ? "TCP" : "UDP";
      out << "  - " << proto << ' ' << conflict.port << " (" << conflict.service << "): " << conflict.reason;
      if (conflict.owner_pid) {
        if (!conflict.owner_name.empty()) {
          out << " [in use by " << conflict.owner_name << ", PID " << *conflict.owner_pid << ']';
          if (is_helios_or_sunshine_process(conflict.owner_name)) {
            duplicate_instance_detected = true;
          }
        } else {
          out << " [in use by PID " << *conflict.owner_pid << ']';
        }
      }
      out << '\n';
    }

    if (duplicate_instance_detected) {
      out << "\nAnother instance of Helios/Sunshine appears to already be running. "
          << "Close the existing instance (or stop SunshineService) before starting Helios again.";
    } else {
      out << "\nClose the conflicting application, or change 'port' in sunshine.conf (default base port: 47989).";
    }

    return out.str();
  }

  /**
   * @brief Returns a string for use as the instance name for mDNS.
   * @param hostname The hostname to use for instance name generation.
   * @return Hostname-based instance name or "Helios" if hostname is invalid.
   */
  std::string mdns_instance_name(const std::string_view &hostname) {
    // Start with the unmodified hostname
    std::string instancename {hostname.data(), hostname.size()};

    // Truncate to 63 characters per RFC 6763 section 7.2.
    if (instancename.size() > 63) {
      instancename.resize(63);
    }

    for (auto i = 0; i < instancename.size(); i++) {
      // Replace any spaces with dashes
      if (instancename[i] == ' ') {
        instancename[i] = '-';
      } else if (!std::isalnum(instancename[i]) && instancename[i] != '-') {
        // Stop at the first invalid character
        instancename.resize(i);
        break;
      }
    }

    return !instancename.empty() ? instancename : "Helios";
  }
}  // namespace net
