# HUTCH 개인용 GitHub 배포

소스와 설치본은 B31l/hutch에 보관한다. GitHub Releases가 설치 파일과 latest.json을 제공하고, 앱이 서명된 설치 파일을 받아 무인 설치 후 재시작한다. 앱 데이터와 외부 음악 폴더는 제거하지 않는다.

## 처음 전환

0.1.0에는 업데이트 기능이 없으므로 GitHub Releases에서 새 설치본을 한 번 실행한다. 이후에는 상단 업데이트 버튼을 사용한다. 다운로드는 클릭 후 시작하며 설치 전 현재 입력값을 저장한다. 음악 다운로드가 진행 중이면 설치를 거부하고 앱을 유지한다.

## 다음 버전 배포

```powershell
cd C:/WorkSpace/hutch
yarn release:patch
# release-notes.md 작성
yarn release:build
git add src src-tauri scripts package.json yarn.lock README.md docs release-notes.md .gitignore
git commit -m "Release: update HUTCH"
yarn release:publish
```

release:patch는 현재 버전의 마지막 숫자를 하나 올린다. release:build는 타입 검사·Rust 검사·웹 빌드·설치본 서명을 수행한다. release:publish는 검증된 파일의 SHA256과 서명 파일 존재를 확인하고 main을 push한 다음 GitHub 릴리스를 발행한다. --draft는 비공개 배포 초안, --prepare-only는 네트워크 없이 메타데이터만 생성한다. 실패한 업로드는 초안 상태로 남아 같은 버전으로 재시도할 수 있다.

LTS는 장기지원 대상으로 실제 선정한 경우만 `yarn release:publish --lts`로 지정한다. 지정 전 앱에는 미지정으로 표시한다. LTS 표시는 지원 기간을 자동으로 보장하지 않으며, 이전 버전으로 내리는 동작도 제공하지 않는다.

## 서명키·데이터

.secrets/updater.key는 개인키다. GitHub·앱에 포함하지 않으며 별도 안전한 위치에 백업해야 한다. 잃어버리면 기존 앱이 새 서명을 신뢰하지 않으므로 수동 재설치가 필요하다. 공개키는 tauri.conf.json에 들어간다. GitHub 인증은 Git Credential Manager에서 실행 중에만 읽으며 설치본에 포함하지 않는다.

설치 직전 편집·스캔을 잠근 상태에서 SQLite 온라인 백업과 커버·다운로드 초안 사본 검증을 수행한다. 백업 실패 시 앱을 종료하지 않는다. 새 버전 최초 실행 시에도 DB 버전 백업을 수행한다. 외부 음악 폴더 전체 백업은 별도 유지한다. 개발 앱은 실사용 업데이트를 설치하지 않는다.

local:backup / local:restore는 계속 사용할 수 있다. local:build / local:install은 수동 설치 및 격리 검증용으로 남아 있다.
