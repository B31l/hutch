# HUTCH

로컬 음악 파일과 메타데이터를 관리하고 재생하는 Windows 앱입니다.

Codex를 활용해 개발 중인 개인 프로젝트입니다.

- Vue, TypeScript, Tauri, Rust, SQLite

## 기능

- 음악 폴더 감시·라이브러리 갱신
- 검색·정렬·앨범·아티스트별 탐색
- 재생 대기열·반복·셔플·재생 위치 복원
- 곡별·일괄 메타데이터 편집
- 커버·파일명 변경·태그 관리
- 변경 이력·복원·외부 수정 충돌 처리
- 다운로드 대기열·라이브러리 가져오기

## 실행

Windows용 Tauri 빌드 환경, Node.js, Yarn 1.22.22, Rust 준비.

```powershell
yarn install --frozen-lockfile
yarn desktop
```

개발·실사용 데이터는 별도 프로필에 저장. 개발에는 음악 복사본 사용.

## 검사

```powershell
yarn run check
yarn test:rust
yarn build
```

현재 릴리스 검사: TypeScript 통과. Rust 54개 통과·3개 별도 검사 대상.

업데이트 UI·미니 플레이어 회귀·무인 설치 교체·DB/음악/커버/초안 보존 검사 통과.

## 설치·업데이트

GitHub Releases에서 설치. 이후 앱 상단 업데이트 버튼 또는 설정 → 업데이트 사용.

```powershell
yarn release:patch
yarn release:build
# 검증한 소스 커밋 후
yarn release:publish
```

## 문서

- [GitHub 배포·서명키 관리](docs/github-release.md)
- [설치·백업·복구](docs/local-use.md)
- [성능 점검](docs/performance-2026-11-30.md)
- [품질 점검](docs/quality-audit-2026-12-01.md)
