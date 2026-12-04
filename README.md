# HUTCH

로컬 음악 파일과 메타데이터를 관리하고 재생하는 Windows 데스크톱 앱입니다. Vue와 Tauri를 사용하며 음악 폴더의 외부 변경을 SQLite 라이브러리와 동기화합니다.

## 주요 기능

- 음악 폴더 감시, 검색·정렬, 앨범·아티스트 탐색, 좋아요와 최근 재생 기록
- 재생 대기열, 반복·셔플, 재생 위치 복원, 접기·펼치기가 가능한 플레이어
- 곡별·일괄 메타데이터 편집, 커버·파일명 변경, 태그·관계 정보 관리
- 변경 이력과 복원 미리보기, 외부 파일 수정 충돌 검토
- YouTube 링크 작업 대기열, 다운로드 초안 편집, 라이브러리 가져오기와 중단 작업 재개
- 개발·실사용 프로필 분리, 설치 전 백업과 버전 변경 시 DB 백업

## 설계에서 다룬 문제

### 파일과 DB의 일관성

운영체제 파일 ID로 같은 볼륨 안에서 이름·위치가 바뀐 파일을 추적합니다. 파일 상태를 비교해 변경된 메타데이터를 읽고 앱 편집값과 외부 변경을 비교해 충돌을 보존합니다. 감시 이벤트 외에 폴더 상태도 재검사하므로 대형 폴더의 전체 상태 검사 비용은 남아 있습니다.

### 편집과 복원의 안전성

원본 오디오 보존, 파일명 충돌 거부, 외부 수정 감지, 일괄 작업 사전 검토를 테스트합니다. 이력 복원은 검토한 대상의 지문을 재확인한 뒤 적용합니다. 앱 프로필 백업은 외부 음악 폴더 전체의 백업과 별개입니다.

### 목록 조회와 화면 갱신

SQLite 제목 정렬 인덱스와 정렬식 개선, 이벤트별 목록 갱신, 큐 저장 분리, 커버 캐시와 요청 재사용을 적용했습니다. 5만 곡 합성 데이터의 특정 목록 조회를 비교하는 재현 스크립트가 있습니다. 이 측정은 앱 전체 시작 시간이나 메모리 사용량을 뜻하지 않습니다.

## 기술 구성

| 영역 | 기술 |
|---|---|
| 화면 | Vue 3, TypeScript, Vite |
| 데스크톱 | Tauri 2, Rust, Windows WebView2 |
| 데이터 | SQLite, rusqlite |
| 파일·메타데이터 | notify, lofty, SHA-256 |
| 검사 | Rust 테스트, Python 화면·성능 검사 |

화면은 Tauri 명령으로 Rust 기능을 호출합니다. Rust는 음악 파일과 SQLite를 처리하고 변경 이벤트를 화면에 전달합니다.

## 구조

| 경로 | 내용 |
|---|---|
| src/views, src/components | 페이지와 화면 구성 요소 |
| src/composables, src/services | 화면 상태와 재생·편집 동작 |
| src/backend | Tauri 명령 호출 |
| src-tauri/src/library | 파일 감시, DB, 편집, 이력, 다운로드 |
| src-tauri/src/player_window.rs | 플레이어 창 동작 |
| src-tauri/src/profile_safety.rs | 프로필 보호와 백업 |
| scripts | 빌드·설치·백업 |
| tests | 화면·워크플로·성능 검사 |
| docs | 사용 절차와 과거 점검 기록 |

## 개발 실행

Windows, Node.js, Yarn Classic 1.22.22, Rust 및 Tauri의 Windows 빌드 환경(MSVC C++ 빌드 도구·WebView2)이 필요합니다. 의존성 버전은 package.json·yarn.lock과 Cargo.toml·Cargo.lock을 기준으로 설치합니다.

```powershell
yarn install --frozen-lockfile
yarn desktop
```

개발 프로필은 com.hutch.app.dev, 실사용 프로필은 com.hutch.app입니다. 개발에는 별도의 테스트 음악 복사본을 연결합니다. 개인 음원·DB·OAuth 설정·빌드 결과는 저장소에 포함하지 않습니다.

## 검사

```powershell
yarn run check
yarn build
yarn test:rust
```

```powershell
python tests/hutch-query-perf.py
python tests/hutch-local-workflow.py
python tests/hutch-single-window-ui.py
```

화면 검사에는 스크립트별 Python·브라우저 자동화 의존성과 실행 중인 테스트 화면 등 추가 준비가 필요합니다. 실제 음원 검사는 별도 파일을 준비해야 합니다.

**2026-12-04 확인:** TypeScript 검사 통과. Rust 일반 검사 51개 통과·1개 실패·3개 제외. 실패 항목은 library::tests::scan_preserves_identity_missing_and_original_bytes의 임시 폴더 경로 단언이며 원인은 아직 확인하지 않았습니다. docs의 과거 통과 기록과 현재 결과를 구분해야 합니다.

## 로컬 설치와 문서

```powershell
yarn local:build
yarn local:install
```

설치·교체 전에는 실사용 앱을 종료합니다. GitHub 소스 업로드만으로 설치된 앱이 업데이트되지는 않습니다.

- [개발·실사용·백업·복구 절차](docs/local-use.md)
- [성능 점검 기록](docs/performance-2026-11-30.md)
- [품질 점검 기록](docs/quality-audit-2026-12-01.md)

## 개발 방식과 현재 범위

Codex를 활용해 구현·수정·검증을 진행하는 개인 프로젝트입니다. 현재 소스와 검증 기록을 정리하는 단계입니다. 실제 Windows 한글 IME, 배율·다중 모니터, 장시간 재생, 대형 커버·네트워크 폴더 성능은 추가 확인이 필요합니다.
