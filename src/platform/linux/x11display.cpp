// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
/**
 * @file src/platform/linux/x11display.cpp
 * @brief Resize the configured XRandR output and preserve the other monitors.
 */
// header include
#include "x11display.h"

// standard includes
#include <atomic>
#include <cmath>
#include <memory>
#include <mutex>
#include <optional>
#include <vector>

// local includes
#include "x11display_policy.h"

// platform-specific includes
#include <X11/extensions/Xrandr.h>

namespace platf::x11 {
  namespace {
    /** @brief CRTC and framebuffer state retained before the first resize. */
    struct saved_mode_t {
      std::string output;  ///< Connector to restore.
      RRCrtc crtc;  ///< Original controller.
      RRMode mode;  ///< Original mode.
      int x, y;  ///< Original placement.
      Rotation rotation;  ///< Original rotation and reflection.
      std::vector<RROutput> outputs;  ///< Outputs sharing this controller.
      int width, height;  ///< Original framebuffer.
    };

    std::mutex mode_mutex;  ///< Serializes mode changes and error-handler scope.
    std::optional<saved_mode_t> original;  ///< Pending restoration.

    /** @brief Original screen configuration for a single-output RandR 1.0 driver. */
    struct legacy_mode_t {
      std::string output;  ///< Original connector, retained across topology changes.
      int width, height;  ///< Physical mode dimensions before rotation.
      Rotation rotation;  ///< Original rotation.
      short rate;  ///< Original refresh rate.
    };

    std::optional<legacy_mode_t> legacy_original;  ///< Compatibility restoration state.
    std::atomic<Display *> checked_display {};  ///< Connection owned by this transaction.
    std::atomic<int> checked_error {};  ///< Asynchronous configuration error.
    std::atomic<XErrorHandler> previous_handler {};  ///< Handler for unrelated connections.

    /** @brief Keep hotplug/configuration errors recoverable on our independent connection. */
    int record_error(Display *display, XErrorEvent *event) {
      if (display == checked_display.load()) {
        checked_error.store(event->error_code);
        return 0;
      }
      auto previous = previous_handler.load();
      return previous ? previous(display, event) : 0;
    }

    /** @brief Hold the server topology and scope asynchronous error collection. */
    class transaction_t {
    public:
      /** @brief Begin a short XRandR transaction. */
      explicit transaction_t(Display *display):
          display(display) {
        checked_display.store(display);
        previous_handler.store(XSetErrorHandler(record_error));
        XGrabServer(display);
      }

      /** @brief Always release the server and restore its error handler. */
      ~transaction_t() {
        XUngrabServer(display);
        XSync(display, False);
        XSetErrorHandler(previous_handler.load());
        checked_display.store(nullptr);
      }

    private:
      Display *display;  ///< Transaction connection.
    };

    /** @brief Resize a framebuffer, retaining its physical DPI. */
    bool screen_size(Display *display, Window root, int width, int height) {
      int screen = DefaultScreen(display);
      int mm_width = std::max(1, int(std::lround(DisplayWidthMM(display, screen) * double(width) / DisplayWidth(display, screen))));
      int mm_height = std::max(1, int(std::lround(DisplayHeightMM(display, screen) * double(height) / DisplayHeight(display, screen))));
      checked_error.store(0);
      XRRSetScreenSize(display, root, width, height, mm_width, mm_height);
      XSync(display, False);
      return checked_error.load() == 0;
    }

    /** @brief Apply one CRTC configuration, checking protocol and asynchronous status. */
    bool crtc_mode(Display *display, XRRScreenResources *resources, const saved_mode_t &target) {
      checked_error.store(0);
      auto status = XRRSetCrtcConfig(display, resources, target.crtc, CurrentTime, target.x, target.y, target.mode, target.rotation, const_cast<RROutput *>(target.outputs.data()), int(target.outputs.size()));
      XSync(display, False);
      return status == RRSetConfigSuccess && checked_error.load() == 0;
    }

    /** @brief Change or restore one selected output without repositioning other CRTCs. */
    bool change(unsigned int width, unsigned int height, const std::string &output, bool restore) {
      if (restore && !original) {
        return true;
      }
      std::unique_ptr<Display, decltype(&XCloseDisplay)> display {XOpenDisplay(nullptr), XCloseDisplay};
      if (!display) {
        return false;
      }
      transaction_t transaction(display.get());
      auto root = DefaultRootWindow(display.get());
      std::unique_ptr<XRRScreenResources, decltype(&XRRFreeScreenResources)> resources {XRRGetScreenResources(display.get(), root), XRRFreeScreenResources};
      if (!resources) {
        return false;
      }
      using output_ptr = std::unique_ptr<XRROutputInfo, decltype(&XRRFreeOutputInfo)>;
      std::vector<output_ptr> infos;
      std::vector<policy::output_t> outputs;
      for (int i = 0; i < resources->noutput; ++i) {
        output_ptr info {XRRGetOutputInfo(display.get(), resources.get(), resources->outputs[i]), XRRFreeOutputInfo};
        if (!info) {
          continue;
        }
        outputs.push_back({std::string(info->name, info->nameLen), info->connection == RR_Connected && info->crtc != None});
        infos.push_back(std::move(info));
      }
      auto selected = policy::select_output(outputs, restore ? original->output : output);
      if (!selected) {
        return false;
      }
      if (!restore && original && original->output != outputs[*selected].name) {
        return false;
      }
      auto &info = infos[*selected];
      std::unique_ptr<XRRCrtcInfo, decltype(&XRRFreeCrtcInfo)> crtc {XRRGetCrtcInfo(display.get(), resources.get(), info->crtc), XRRFreeCrtcInfo};
      if (!crtc || !crtc->mode || crtc->noutput != 1) {
        return false;
      }
      int screen = DefaultScreen(display.get());
      saved_mode_t before {outputs[*selected].name, info->crtc, crtc->mode, crtc->x, crtc->y, crtc->rotation, std::vector<RROutput>(crtc->outputs, crtc->outputs + crtc->noutput), DisplayWidth(display.get(), screen), DisplayHeight(display.get(), screen)};
      auto target = restore ? *original : before;
      if (!restore) {
        double current_rate = 0, best = std::numeric_limits<double>::max();
        bool found = false;
        for (int i = 0; i < resources->nmode; ++i) {
          auto &mode = resources->modes[i];
          if (mode.id == before.mode && mode.hTotal && mode.vTotal) {
            current_rate = double(mode.dotClock) / mode.hTotal / mode.vTotal;
          }
        }
        for (int i = 0; i < info->nmode; ++i) {
          for (int j = 0; j < resources->nmode; ++j) {
            auto &mode = resources->modes[j];
            auto size = policy::dimensions(mode.width, mode.height, crtc->rotation & (RR_Rotate_90 | RR_Rotate_270));
            if (mode.id != info->modes[i] || size != std::pair {width, height}) {
              continue;
            }
            double rate = mode.hTotal && mode.vTotal ? double(mode.dotClock) / mode.hTotal / mode.vTotal : 0;
            double distance = mode.id == before.mode ? -1 : std::abs(rate - current_rate);
            if (distance < best) {
              target.mode = mode.id;
              best = distance;
              found = true;
            }
          }
        }
        if (!found) {
          return false;
        }
      }
      auto mode = std::find_if(resources->modes, resources->modes + resources->nmode, [&](const auto &item) {
        return item.id == target.mode;
      });
      if (mode == resources->modes + resources->nmode) {
        return false;
      }
      auto size = policy::dimensions(mode->width, mode->height, target.rotation & (RR_Rotate_90 | RR_Rotate_270));
      std::vector<policy::rectangle_t> rectangles {{target.x, target.y, int(size.first), int(size.second)}};
      for (int i = 0; i < resources->ncrtc; ++i) {
        if (resources->crtcs[i] == target.crtc) {
          continue;
        }
        std::unique_ptr<XRRCrtcInfo, decltype(&XRRFreeCrtcInfo)> other {XRRGetCrtcInfo(display.get(), resources.get(), resources->crtcs[i]), XRRFreeCrtcInfo};
        if (other && other->mode) {
          rectangles.push_back({other->x, other->y, int(other->width), int(other->height)});
        }
      }
      auto needed = policy::framebuffer(rectangles);
      int min_width, min_height, max_width, max_height;
      if (!needed || !XRRGetScreenSizeRange(display.get(), root, &min_width, &min_height, &max_width, &max_height)) {
        return false;
      }
      target.width = std::max({min_width, needed->first, restore ? target.width : 0});
      target.height = std::max({min_height, needed->second, restore ? target.height : 0});
      if (target.width > max_width || target.height > max_height) {
        return false;
      }
      if (!screen_size(display.get(), root, std::max(before.width, target.width), std::max(before.height, target.height))) {
        return false;
      }
      if (!crtc_mode(display.get(), resources.get(), target)) {
        screen_size(display.get(), root, before.width, before.height);
        return false;
      }
      if (!screen_size(display.get(), root, target.width, target.height)) {
        crtc_mode(display.get(), resources.get(), before);
        screen_size(display.get(), root, before.width, before.height);
        return false;
      }
      if (restore) {
        original.reset();
      } else if (!original && (before.mode != target.mode || before.width != target.width || before.height != target.height)) {
        original = before;
      }
      return true;
    }

    /** @brief Support screen-only drivers after proving that no other active output can be affected. */
    bool change_legacy(unsigned int width, unsigned int height, const std::string &output, bool restore) {
      if (restore && !legacy_original) {
        return true;
      }
      std::unique_ptr<Display, decltype(&XCloseDisplay)> display {XOpenDisplay(nullptr), XCloseDisplay};
      if (!display) {
        return false;
      }
      transaction_t transaction(display.get());
      const auto root = DefaultRootWindow(display.get());
      std::unique_ptr<XRRScreenResources, decltype(&XRRFreeScreenResources)> resources {XRRGetScreenResources(display.get(), root), XRRFreeScreenResources};
      if (!resources) {
        return false;
      }
      std::vector<policy::output_t> outputs;
      for (int i = 0; i < resources->noutput; ++i) {
        std::unique_ptr<XRROutputInfo, decltype(&XRRFreeOutputInfo)> info {XRRGetOutputInfo(display.get(), resources.get(), resources->outputs[i]), XRRFreeOutputInfo};
        if (info) {
          outputs.push_back({std::string(info->name, info->nameLen), info->connection == RR_Connected && info->crtc != None});
        }
      }
      const auto selected = policy::select_output(outputs, restore ? legacy_original->output : output);
      if (std::count_if(outputs.begin(), outputs.end(), [](const auto &item) {
            return item.active;
          }) != 1 ||
          !selected || (legacy_original && legacy_original->output != outputs[*selected].name)) {
        return false;
      }
      std::unique_ptr<XRRScreenConfiguration, decltype(&XRRFreeScreenConfigInfo)> config {XRRGetScreenInfo(display.get(), root), XRRFreeScreenConfigInfo};
      if (!config) {
        return false;
      }
      Rotation rotation {};
      int count = 0;
      const auto current = XRRConfigCurrentConfiguration(config.get(), &rotation);
      const auto sizes = XRRConfigSizes(config.get(), &count);
      if (!sizes || current >= count) {
        return false;
      }
      const legacy_mode_t before {outputs[*selected].name, sizes[current].width, sizes[current].height, rotation, XRRConfigCurrentRate(config.get())};
      for (int i = 0; i < count; ++i) {
        const auto actual = policy::dimensions(sizes[i].width, sizes[i].height, rotation & (RR_Rotate_90 | RR_Rotate_270));
        const bool matches = restore ? sizes[i].width == legacy_original->width && sizes[i].height == legacy_original->height : actual == std::pair {width, height};
        if (!matches) {
          continue;
        }
        checked_error.store(0);
        const auto status = restore ? XRRSetScreenConfigAndRate(display.get(), config.get(), root, i, legacy_original->rotation, legacy_original->rate, CurrentTime) : XRRSetScreenConfig(display.get(), config.get(), root, i, rotation, CurrentTime);
        XSync(display.get(), False);
        if (status != RRSetConfigSuccess || checked_error.load() != 0) {
          return false;
        }
        if (restore) {
          legacy_original.reset();
        } else if (!legacy_original && current != i) {
          legacy_original = before;
        }
        return true;
      }
      return false;
    }
  }  // namespace

  bool set_resolution(unsigned int width, unsigned int height, const std::string &output) {
    std::lock_guard lock {mode_mutex};
    if (legacy_original) {
      return change_legacy(width, height, output, false);
    }
    if (change(width, height, output, false)) {
      return true;
    }
    return !original && change_legacy(width, height, output, false);
  }

  bool restore_resolution() {
    std::lock_guard lock {mode_mutex};
    return legacy_original ? change_legacy(0, 0, {}, true) : change(0, 0, {}, true);
  }
}  // namespace platf::x11
