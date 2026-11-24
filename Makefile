MANIFEST := flatpak/cz.luminance_rs.Luminance_Rs.yml
APP_ID := cz.luminance_rs.Luminance_Rs

.PHONY: vendor flatpak install bundle test dist exe deb arch appimage apk build-arm

vendor:
	mkdir -p .cargo
	cargo vendor --locked --versioned-dirs vendor > .cargo/config.toml

flatpak: vendor
	flatpak run org.flatpak.Builder --user --force-clean build-dir $(MANIFEST)

install: vendor
	flatpak run org.flatpak.Builder --user --install --force-clean build-dir $(MANIFEST)

bundle: install
	flatpak build-bundle ~/.local/share/flatpak/repo luminance-rs.flatpak $(APP_ID)

test:
	cargo test

# Release packages into dist/ (see build.py)
dist:
	./build.py all

exe:
	./build.py exe

deb:
	./build.py deb

appimage:
	./build.py appimage

arch:
	./build.py arch

apk:
	./build.py apk

build-arm:
	./build.py build-arm
