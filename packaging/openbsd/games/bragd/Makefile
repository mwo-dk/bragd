COMMENT =		play, study and keep board games

GH_ACCOUNT =		mwo-dk
GH_PROJECT =		bragd
GH_TAGNAME =		v1.0.0

# The built frontend (gui/dist), a file of the release: npm cannot
# fetch during the build.
SITES.f =		https://github.com/mwo-dk/bragd/releases/download/${GH_TAGNAME}/
DISTFILES.f =		bragd-frontend-${GH_TAGNAME}.tar.gz

CATEGORIES =		games

HOMEPAGE =		https://github.com/mwo-dk/bragd

MAINTAINER =		Michael W. Olesen <michael.w.olesen@gmail.com>

# MIT
PERMIT_PACKAGE =	Yes

# From `make port-lib-depends-check`; check it again at each release.
WANTLIB +=		${MODCARGO_WANTLIB}
WANTLIB +=		cairo dbus-1 gdk-3 gdk_pixbuf-2.0 gio-2.0 glib-2.0
WANTLIB +=		gobject-2.0 gtk-3 javascriptcoregtk-4.1 m soup-3.0
WANTLIB +=		webkit2gtk-4.1

MODULES =		devel/cargo

LIB_DEPENDS =		devel/libsoup3 \
			www/webkitgtk4 \
			x11/gtk+3

# librsvg: GTK draws the SVG icons through it, loaded at run time.
RUN_DEPENDS =		devel/desktop-file-utils \
			x11/gnome/librsvg \
			x11/gtk+4,-guic

CONFIGURE_STYLE =	cargo

SEPARATE_BUILD =	Yes

MODCARGO_INSTALL_TARGET_PATHS =	gui/src-tauri crates/bragd-helper

post-extract:
	mv ${WRKDIR}/dist ${WRKSRC}/gui/dist

# Bragd's Libraries need the SQLite that libsqlite3-sys brings (with FTS5)
# and its bindings. The cargo module removes that copy after extracting, so
# it comes back from the crate's archive.
post-patch:
	cd ${MODCARGO_VENDOR_DIR} && for d in libsqlite3-sys-*; do \
		tar -xzf ${DISTDIR}/cargo/$$d.tar.gz $$d/sqlite3; done

post-install:
	${INSTALL_DATA_DIR} ${PREFIX}/share/applications \
		${PREFIX}/share/icons/hicolor/128x128/apps
	${INSTALL_DATA} ${WRKSRC}/packaging/bsd/bragd.desktop \
		${PREFIX}/share/applications/
	${INSTALL_DATA} ${WRKSRC}/assets/brand/icons/128x128.png \
		${PREFIX}/share/icons/hicolor/128x128/apps/bragd.png

.include "crates.inc"

.include <bsd.port.mk>
