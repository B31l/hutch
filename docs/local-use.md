# HUTCH 개발·실사용 절차

현재는 GitHub 릴리스와 앱 내 업데이트를 사용한다. 배포 방법은 [GitHub 배포](github-release.md)를 따른다. 아래 로컬 명령은 수동 설치와 백업·복구용으로 유지한다.

## 환경 분리

| 항목 | 개발 | 실사용 |
|---|---|---|
| 실행 | `yarn desktop` | 시작 메뉴의 HUTCH |
| 실행 파일 | `hutch.exe` (debug) | `hutch-app.exe` |
| DB·다운로드 초안 | `%APPDATA%/com.hutch.app.dev` | `%APPDATA%/com.hutch.app` |
| 화면 설정·재생 위치 등 WebView 저장소 | `%LOCALAPPDATA%/com.hutch.app.dev` | `%LOCALAPPDATA%/com.hutch.app` |
| 음악 폴더 | 테스트 음악 복사본 | 실제 음악 폴더 |

DB 파일 이름은 `hutch.db`다. 이미지 이력 등 DB 안의 데이터도 같이 보관된다. 음악 파일의 커버는 해당 파일의 ID3에 포함된다. 같은 음악 폴더나 상하위 폴더를 개발·실사용 양쪽에 연결하지 않도록 연결 단계에서 검사한다. 최초 실사용 앱에는 폴더가 지정되지 않는다.

## 처음 설치하기

PowerShell에서 프로젝트 폴더로 이동한다.

```powershell
cd C:/WorkSpace/hutch
yarn local:build
yarn local:install
```

이미 제공된 설치본이 있으면 `local:build`를 반복하지 않고 `yarn local:install`부터 수행한다. 설치 파일은 `local-builds/production/버전/`에 있으며, 체크섬이 같은 파일만 설치한다. 설치 후 시작 메뉴의 HUTCH를 열고 실제 음악 폴더를 연결한다. 개발 DB를 복사할 필요가 없다.

## 평소 개발·교체 순서

1. 실사용 앱에서 발견한 불편을 기록한다.
2. `yarn desktop`으로 개발 앱을 열고 테스트 음악으로 수정한다. 실사용 앱은 계속 켜둬도 된다. `yarn dev`를 별도로 중복 실행하지 않는다.
3. 기능·화면을 확인한다. 입력한 ID3는 테스트 음악에만 기록된다.
4. 다음 버전으로 변경하고 설치본을 만든다.

```powershell
yarn local:version 0.1.1
yarn local:build
```

5. **실사용 앱만 종료한 뒤** 설치한다.

```powershell
yarn local:install
```

6. 시작 메뉴의 HUTCH를 다시 열어 확인한다. 개발 앱에 들어간 변경은 이 설치 단계 전까지 실사용 앱에 적용되지 않는다.

`local:build`는 타입 검사·Rust 테스트·웹 빌드·실사용 설치본 생성을 수행한다. 실제 다운로드와 재생 같은 동작은 개발 앱에서 별도로 확인한다. 완료된 같은 버전의 설치본은 덮어쓰지 않는다. 버전은 package.json·Cargo.toml·Cargo.lock·Tauri 설정에 함께 반영된다.

## 명령 구분

| 명령 | 용도 |
|---|---|
| `yarn desktop` | 테스트 데이터로 개발 앱 실행 |
| `yarn run check` | TypeScript 검사. Yarn 1의 `yarn check`는 다른 내장 명령이므로 `run` 포함 |
| `yarn test:rust` | 격리 파일·DB 테스트 |
| `yarn build` | 웹 화면만 빌드. 실사용 설치본은 만들지 않음 |
| `yarn desktop:build` | 설치 프로그램 없는 실행 파일. 보통 사용할 필요 없음 |
| `yarn local:version 0.1.1` | 다음 설치본 버전 지정 |
| `yarn local:build` | 개인용 설치본 만들기 |
| `yarn local:install` | 체크섬 확인 → 실사용 데이터 백업 → 덮어 설치 |
| `yarn local:backup` | 실사용 앱 종료 후 수동 백업 |
| `yarn local:restore -Snapshot "백업 폴더 전체 경로"` | 실사용 앱 종료 후 백업 복원 |

개발 실행을 기본 설정으로 직접 호출해 실사용 DB를 여는 것을 막았다. 개발은 `yarn desktop`을 사용한다.

## 데이터 보존·복구

- 설치 스크립트는 앱을 종료한 상태에서 프로필·WebView 저장소를 `local-backups/`에 백업한다. 파일별 SHA-256을 검사하며 다운로드 초안도 보존한다. 도구 실행 파일과 누적 백업은 중복 백업하지 않는다.
- 다른 버전을 처음 실행할 때 DB를 열어 변경하기 전에 SQLite 온라인 백업을 남긴다. WAL에 남은 데이터도 포함한다. 위치는 앱 데이터의 `backups/`다.
- 더 최신 버전에서 사용한 프로필을 이전 앱으로 여는 것은 차단한다. 예전 설치 파일만 덮어써서 복구하지 않는다.
- 설치·제거 프로그램은 앱 데이터와 외부 음악 폴더를 삭제하지 않는다. 업데이트하려고 먼저 제거할 필요가 없다.
- 복원 전 데이터는 `.before-restore-*` 폴더에 남는다. 손상된 백업은 거부한다.

이 백업은 앱 상태 보호용이다. **외부 음악 폴더 전체를 복제하는 백업은 아니다.** 설치 과정은 음악 파일을 수정하지 않는다. 새 버전 사용 후 직접 편집한 MP3까지 예전 상태로 되돌리려면 별도의 음악 백업이나 편집 이력이 필요하다.

첫 사용은 실제 음악 일부가 들어 있는 별도 폴더로 시작하고, 다운로드·편집·재생·재시작 경험을 확인한 다음 범위를 늘린다.


## 이번 설치본 검증 결과

0.1.0 실사용 설치본을 생성했다. 격리된 Verification 환경에서 0.1.0 → 0.1.1 업데이트, 제거 후 재설치, DB 무결성 및 MP3·커버·다운로드 초안·태그·좋아요·최근 기록 보존을 확인했다. 실사용 프로필은 사용하지 않았다.

최종 검사는 TypeScript 통과, Rust 52건 통과·3건 별도 실행 대상, 로컬 백업·복원 검증 통과다. 설치 검증 기록은 tests/hutch-installed-release-qa/report.json에 남겼다.
