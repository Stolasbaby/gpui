gpui: Keep a `list` from skipping rows when scrolling up after a resize or
loading older messages with estimated heights. Scrolling back down uses the
heights measured on the way up. Adding or removing rows above the viewport
also keeps a pending scroll while a message finishes loading.
