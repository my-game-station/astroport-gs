# MyGS capture and session socket

Streamscope, MyGS's nested compositor, captures AstroPort's fullscreen SDL Vulkan window.
The adapter returns `native_frames: false` from `launch.plan` and advertises `metrics` and
`live`. Streamed launches use fullscreen. Local launches use the existing fullscreen setting.
On Linux the renderer uses Wayland or X11 through Xwayland. It reads the window's drawable
pixel size before creating the Vulkan swapchain and updates it on SDL window events.

MyGS supplies `MSS_SESSION_SOCKET` and `MSS_SESSION_PROTOCOL=2`. The renderer connects to the
same user's private Unix sequenced-packet socket. After a version 2 `welcome`, it sends
`{"type":"hello","version":2,"frames":false}` without file descriptors. The host acknowledges with
`{"type":"accepted","version":2,"frames":false}`.

- `metrics.subscribe` controls reports for `game_fps` and `frame_time_ms`. The catalog's minimum
  interval is one second.
- `settings.apply` goes to the bridge and returns `settings.applied`. Controller haptics are
  supported, and live window resizing in windowed mode. A frame cap is refused with "Applies at
  the next start": it is also a patch of the game's code. An applied resolution is followed by the
  existing `output` notification.
- After a disconnect, the client reconnects and the host sends a fresh subscription.

`bridge/examples/session_host.rs` provides a protocol 2 fixture for metrics, settings, and
reconnection. It accepts the same descriptor-free hello as MyGS.
