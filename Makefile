PREFIX ?= /usr
DESTDIR ?=
CARGO_TARGET_DIR ?= target
STAGE := target/stage
SHARE := $(DESTDIR)$(PREFIX)/share
APP_ID := org.talesam.Pulse
LANGUAGES := $(patsubst po/%.po,%,$(wildcard po/*.po))

.PHONY: build install run check pot

build:
	cargo build --release --locked

# Installs what `build` made; run it first.
install:
	install -Dm755 $(CARGO_TARGET_DIR)/release/pulse-game $(DESTDIR)$(PREFIX)/bin/pulse-game
	install -Dm644 data/fonts/Rubik-Bold.ttf $(SHARE)/pulse-game/fonts/Rubik-Bold.ttf
	install -Dm644 data/fonts/OFL.txt $(SHARE)/licenses/pulse-game/Rubik-OFL.txt
	install -Dm644 data/$(APP_ID).svg $(SHARE)/icons/hicolor/scalable/apps/$(APP_ID).svg
	install -Dm644 data/pulse-android.svg \
		$(SHARE)/icons/hicolor/scalable/actions/pulse-android.svg
	install -Dm644 data/$(APP_ID).desktop $(SHARE)/applications/$(APP_ID).desktop
	install -Dm644 data/$(APP_ID).metainfo.xml $(SHARE)/metainfo/$(APP_ID).metainfo.xml
	for language in $(LANGUAGES); do \
		install -d $(SHARE)/locale/$$language/LC_MESSAGES && \
		msgfmt -o $(SHARE)/locale/$$language/LC_MESSAGES/pulse-game.mo po/$$language.po \
			|| exit 1; \
	done

# The program finds its font and translations beside itself, so a staged copy
# runs without being installed.
run: build
	$(MAKE) install DESTDIR=$(STAGE)
	$(STAGE)$(PREFIX)/bin/pulse-game

check:
	cargo fmt --check
	cargo clippy --locked --all-targets --config 'build.warnings="deny"'
	cargo test --locked
	for po in po/*.po; do msgfmt --check -o /dev/null $$po || exit 1; done
	desktop-file-validate data/$(APP_ID).desktop
	appstreamcli validate --no-net data/$(APP_ID).metainfo.xml

pot:
	xgettext --language=Rust --from-code=UTF-8 --add-location=file --sort-by-file \
		--keyword=tr --keyword=msgid --flag=tr:1:pass-c-format \
		--package-name=pulse-game --output=po/pulse-game.pot src/*.rs
