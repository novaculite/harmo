#!/bin/bash
# harmo 완전 제거 (harmo 실행 파일이 없어도 동작)
#   - Finder 빠른 동작 (언어별 이름과 상관없이, 내용의 표식으로 찾음)
#   - Homebrew Cask 설치본
#   - cargo install / 직접 복사한 실행 파일
# 사용: scripts/uninstall.sh [-y]
set -u
YES=0; [ "${1:-}" = "-y" ] && YES=1

SERVICES="$HOME/Library/Services"
targets=()

# 1) 빠른 동작
if [ -d "$SERVICES" ]; then
  while IFS= read -r -d '' wf; do
    if grep -qE 'harmo-quick-action|/opt/homebrew/bin/harmo' "$wf/Contents/document.wflow" 2>/dev/null; then
      targets+=("$wf")
    fi
  done < <(find "$SERVICES" -maxdepth 1 -name '*.workflow' -print0)
fi

# 2) Homebrew Cask
BREW_CASK=0
if command -v brew >/dev/null 2>&1 && brew list --cask harmo >/dev/null 2>&1; then
  BREW_CASK=1
fi

# 3) 실행 파일 (brew 링크는 brew가 처리)
for b in "$HOME/.cargo/bin/harmo" /usr/local/bin/harmo /opt/homebrew/bin/harmo; do
  [ -e "$b" ] || continue
  if [ -L "$b" ] && readlink "$b" | grep -q Caskroom; then continue; fi
  targets+=("$b")
done

if [ ${#targets[@]} -eq 0 ] && [ $BREW_CASK -eq 0 ]; then
  echo "harmo가 설치되어 있지 않습니다."
  exit 0
fi

echo "제거 대상:"
[ $BREW_CASK -eq 1 ] && echo "  brew cask: harmo"
for t in "${targets[@]}"; do echo "  $t"; done

if [ $YES -eq 0 ]; then
  read -r -p "제거할까요? [y/N] " ans
  case "$ans" in y|Y|yes|YES) ;; *) echo "취소했습니다."; exit 1 ;; esac
fi

if [ $BREW_CASK -eq 1 ]; then
  brew uninstall --cask --zap harmo || echo "!! brew 제거 실패 — 나머지를 계속 진행합니다"
fi
for t in "${targets[@]}"; do
  [ -e "$t" ] || continue        # brew zap이 이미 지운 경우
  rm -rf -- "$t" && echo "삭제: $t"
done

[ -x /System/Library/CoreServices/pbs ] && /System/Library/CoreServices/pbs -flush >/dev/null 2>&1
echo "완료"
