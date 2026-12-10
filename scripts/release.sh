#!/bin/bash
# harmo 릴리스: Universal 빌드 → 빠른 동작 번들 → 서명 → 공증 → zip → GitHub Release → tap Cask 갱신
#
# 사용: scripts/release.sh            (Cargo.toml의 version 사용)
#
# 환경 변수 (기본값 있음, 바꿀 때만 지정)
#   GITHUB_OWNER        기본 novaculite
#   SIGN_IDENTITY       기본 "Developer ID Application: Minjae Kwon (8L5J9964E5)"  (빈 값이면 서명·공증 생략)
#   NOTARY_PROFILE      기본 harmo-notary  (빈 값이면 공증 생략)
#   TAP_DIR             homebrew-tap 로컬 경로 (기본: ../homebrew-tap)
set -euo pipefail
cd "$(dirname "$0")/.."

# 터미널이 rustup 설치 전에 열렸어도 cargo/rustup을 찾도록
[ -d "$HOME/.cargo/bin" ] && export PATH="$HOME/.cargo/bin:$PATH"
command -v rustup >/dev/null || { echo "rustup이 없습니다: https://rustup.rs"; exit 1; }

GITHUB_OWNER="${GITHUB_OWNER:-novaculite}"
SIGN_IDENTITY="${SIGN_IDENTITY-Developer ID Application: Minjae Kwon (8L5J9964E5)}"
NOTARY_PROFILE="${NOTARY_PROFILE-harmo-notary}"
TAP_DIR="${TAP_DIR:-../homebrew-tap}"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
TAG="v$VERSION"
DIST="dist"
ZIP="$DIST/harmo-$VERSION-macos-universal.zip"

echo "==> harmo $VERSION 빌드"
rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
export MACOSX_DEPLOYMENT_TARGET=11.0
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin

rm -rf "$DIST" && mkdir -p "$DIST/pkg"
lipo -create -output "$DIST/pkg/harmo" \
  target/aarch64-apple-darwin/release/harmo \
  target/x86_64-apple-darwin/release/harmo
cp README.md LICENSE "$DIST/pkg/"
# Homebrew Cask의 service 항목으로 설치할 Finder 빠른 동작 번들
"$DIST/pkg/harmo" --export-service "$DIST/pkg"
lipo -info "$DIST/pkg/harmo"

if [ -n "${SIGN_IDENTITY:-}" ]; then
  echo "==> 서명"
  codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" "$DIST/pkg/harmo"
  codesign --verify --strict --verbose=2 "$DIST/pkg/harmo"
else
  echo "!! SIGN_IDENTITY 없음 — 서명 생략 (배포용으로는 Gatekeeper에 막힘)"
fi

ditto -c -k "$DIST/pkg" "$ZIP"

if [ -n "${SIGN_IDENTITY:-}" ] && [ -n "${NOTARY_PROFILE:-}" ]; then
  echo "==> 공증"
  xcrun notarytool submit "$ZIP" --keychain-profile "$NOTARY_PROFILE" --wait
  # 단일 바이너리는 staple 불가 — 실행 시 온라인으로 공증 확인됨
fi

SHA=$(shasum -a 256 "$ZIP" | awk '{print $1}')
echo "==> sha256 $SHA"

echo "==> GitHub Release $TAG"
if gh release view "$TAG" --repo "$GITHUB_OWNER/harmo" >/dev/null 2>&1; then
  gh release upload "$TAG" "$ZIP" --repo "$GITHUB_OWNER/harmo" --clobber
else
  gh release create "$TAG" "$ZIP" --repo "$GITHUB_OWNER/harmo" \
    --title "harmo $VERSION" --generate-notes
fi

CASK="$TAP_DIR/Casks/harmo.rb"
if [ -f "$CASK" ]; then
  echo "==> Cask 갱신: $CASK"
  sed -i '' -e "s/^  version \".*\"/  version \"$VERSION\"/" \
            -e "s/^  sha256 \".*\"/  sha256 \"$SHA\"/" "$CASK"
  echo "   확인 후: (cd $TAP_DIR && git commit -am \"harmo $VERSION\" && git push)"
fi
echo "완료"
