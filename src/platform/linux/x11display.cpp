/**
 * @file src/platform/linux/x11display.cpp
 * @brief XRandR screen resolution changes without invoking shell commands.
 */
// header include
#include "x11display.h"

// standard includes
#include <memory>
#include <mutex>
#include <optional>

// platform-specific includes
#include <X11/extensions/Xrandr.h>

namespace platf::x11 {
  namespace {
    /** @brief Original X11 mode retained across consecutive client connections. */
    struct saved_mode_t {
      int width;  ///< Original pixel width.
      int height;  ///< Original pixel height.
      Rotation rotation;  ///< Original screen rotation.
      short rate;  ///< Original refresh rate.
    };

    std::mutex mode_mutex;  ///< Serializes changes from session and revert threads.
    std::optional<saved_mode_t> original;  ///< Pending mode restoration.

    /**
     * @brief Apply a supported size, or restore the mode saved by a prior change.
     * @param width Requested pixel width; ignored when restoring.
     * @param height Requested pixel height; ignored when restoring.
     * @param restore Whether to restore the original screen mode.
     * @return True if the requested mode was applied or no restoration was needed.
     */
    bool change(unsigned int width, unsigned int height, bool restore) {
      std::lock_guard lock {mode_mutex};
      if (restore && !original) {
        return true;
      }
      std::unique_ptr<Display, decltype(&XCloseDisplay)> display {XOpenDisplay(nullptr), XCloseDisplay};
      if (!display) {
        return false;
      }
      const auto root = DefaultRootWindow(display.get());
      std::unique_ptr<XRRScreenConfiguration, decltype(&XRRFreeScreenConfigInfo)> config {
        XRRGetScreenInfo(display.get(), root),
        XRRFreeScreenConfigInfo
      };
      if (!config) {
        return false;
      }
      Rotation rotation {};
      const auto current = XRRConfigCurrentConfiguration(config.get(), &rotation);
      int count {};
      const auto sizes = XRRConfigSizes(config.get(), &count);
      if (!sizes || current >= count) {
        return false;
      }
      const saved_mode_t before {sizes[current].width, sizes[current].height, rotation, XRRConfigCurrentRate(config.get())};
      const auto target_width = restore ? original->width : width;
      const auto target_height = restore ? original->height : height;
      for (int index = 0; index < count; ++index) {
        if (sizes[index].width != target_width || sizes[index].height != target_height) {
          continue;
        }
        const auto status = restore ?
                              XRRSetScreenConfigAndRate(display.get(), config.get(), root, index, original->rotation, original->rate, CurrentTime) :
                              XRRSetScreenConfig(display.get(), config.get(), root, index, rotation, CurrentTime);
        XSync(display.get(), False);
        if (status != RRSetConfigSuccess) {
          return false;
        }
        if (restore) {
          original.reset();
        } else if (!original && (before.width != target_width || before.height != target_height)) {
          original = before;
        }
        return true;
      }
      return false;
    }
  }  // namespace

  bool set_resolution(unsigned int width, unsigned int height) {
    return change(width, height, false);
  }

  bool restore_resolution() {
    return change(0, 0, true);
  }
}  // namespace platf::x11
