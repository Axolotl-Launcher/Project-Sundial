<!-- SPDX-FileCopyrightText: 2026-2027 Axolotl Team -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->

# macOS packaging

The Rust binary is `axlauncher` from `host/macos`. Include the icon,
property list and both font licenses in the app bundle.

## Layout a bundle must have

```
Axolotl-2.0.app/
  Contents/
    Info.plist
    MacOS/axlauncher        <- node scripts/desktop.ts build
    Resources/AppIcon.icns
    Resources/licenses/NotoSansSC-OFL.txt
    Resources/licenses/Onest-OFL.txt
```

## Info.plist

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN"
  "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Axolotl</string>
  <key>CFBundleDisplayName</key><string>Axolotl</string>
  <key>CFBundleIdentifier</key><string>com.axolotl.axlauncher</string>
  <key>CFBundleVersion</key><string>2.0.0-beta.0</string>
  <key>CFBundleShortVersionString</key><string>2.0.0-beta.0</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleExecutable</key><string>axlauncher</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
</dict>
</plist>
```

## Building

```bash
node scripts/desktop.ts build
mkdir -p "Axolotl-2.0.app/Contents/MacOS" "Axolotl-2.0.app/Contents/Resources/licenses"
cp target/release/axlauncher "Axolotl-2.0.app/Contents/MacOS/"
cp packaging/macos/Info.plist "Axolotl-2.0.app/Contents/"
cp packaging/icons/axolotl-launcher.icns "Axolotl-2.0.app/Contents/Resources/AppIcon.icns"
cp frontend/ui/assets/{NotoSansSC,Onest}-OFL.txt "Axolotl-2.0.app/Contents/Resources/licenses/"
```

## Signing and notarising

For distribution, set `AXLAUNCHER_MACOS_SIGN_IDENTITY` to the same Developer ID
Application identity you will use for the bundle before building. The build
signs every worker library before embedding it so the process can load it with
hardened runtime library validation enabled. Then sign and notarize the bundle:

```bash
codesign --force --options runtime --sign "$AXLAUNCHER_MACOS_SIGN_IDENTITY" "Axolotl-2.0.app"
xcrun notarytool submit "Axolotl-2.0.app" --keychain-profile <profile> --wait
xcrun stapler staple "Axolotl-2.0.app"
```

Both steps need an Apple Developer account and credentials that must never be
committed. Wire them into CI as repository secrets when distribution starts.

## Verified on macOS

The `host/macos` code compiled on a Mac for the first time in the CI
`Desktop Rust (macos-15)` job on 2026-12-28. That job passed workspace lint,
the desktop workspace tests, the opt-in developer tools tests, and the
embedded worker library smoke test. Offscreen rendering is Linux-only and is
not run on macOS. Packaging, signing and notarisation are not automated yet.
