# The window of Tiro's disk image, as dmgbuild reads it (tools/package.sh): the app on the
# left, the Applications folder on the right and an arrow between them, so that installing
# is one drag. The arrow is dmgbuild's own, drawn on no background: it reads in light and dark.
app = defines["app"]  # noqa: F821, dmgbuild hands over what -D gave
files = [app]
symlinks = {"Applications": "/Applications"}
icon = app + "/Contents/Resources/tiro.icns"
format = "UDZO"
background = "builtin-arrow"
window_rect = ((200, 200), (640, 280))
default_view = "icon-view"
icon_size = 128
text_size = 13
icon_locations = {"Tiro.app": (140, 120), "Applications": (500, 120)}
