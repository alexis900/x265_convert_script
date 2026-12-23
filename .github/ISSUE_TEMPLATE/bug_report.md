---
name: Bug report
about: Report a bug or unintended behavior
title: "## [#XX - Brief description of the bug]"
labels: bug
assignees: ''

---

**Creation date:** YYYY-MM-DD
**Author:** @{{ github.actor }}
**Status:** ☐ Open ☐ In progress ☐ In review ☐ Closed
**Severity:** ☐ Minor ☐ Major ☐ Critical

---

### 📝 Summary

Describe the issue and how it negatively affects functionality.

---

### 🔁 Steps to Reproduce

1. Run this command: `convert_x265 --input "video.mp4"`
2. Observe the issue in output
3. Confirm it occurs consistently

---

### ✅ Expected Behavior

Explain what should ideally happen instead.

---

### ❌ Actual Behavior

What is happening instead? Include error messages, unexpected output, or behavior.

---

### 🧪 Environment

- OS: Debian / Ubuntu / Arch / etc.
- Rust version: `rustc --version`
- ffmpeg version: `ffmpeg -version`
- Dependencies: ffprobe, mediainfo, etc.

---

### ⚠️ Affected Components

List of impacted modules or functions.

---

### 📋 Logs and Output

Paste any relevant logs or terminal output.

---

### ✅ Acceptance Criteria

- [ ] Issue is reproducible and clearly defined
- [ ] Fixed version no longer triggers the bug
- [ ] No regressions in related functionality
- [ ] Logging and cleanup function correctly

---

### 📎 Additional Context

Screenshots, linked issues, and system-specific anomalies.
