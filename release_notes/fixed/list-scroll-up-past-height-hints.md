gpui: Keep a `list` from skipping rows when scrolling up after a resize or
loading older messages with estimated heights. Adding or removing rows above
the viewport also keeps a pending scroll while a message finishes loading.
