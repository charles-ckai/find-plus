# find+ Agent Instructions

## Build Artifact Cleanup

- After every successful build, delete obsolete artifacts from previous builds to free disk space, keeping only the newest build result necessary for verification or release.
- Focus cleanup on outdated packages/staging directories under `dist/` and stale temporary build directories under `target/tmp/`. Do not delete source files, tracked `runtime/` assets, user data, or caches still required by the current build.
