---
name: Feature request
about: Propose a new feature or improvement for the project
title: "## [#XX - Descriptive feature title]"
labels: enhancement
assignees: ''

---

**Creation date:** YYYY-MM-DD
**Author:** @{{ github.actor }}
**Status:** [ ] Open [ ] In progress [ ] In review [ ] Closed
**Type:** [ ] Enhancement [ ] Proposal [ ] New plugin

---

### 📝 Summary

Briefly describe the proposed feature or idea. Include the context, current limitations, and expected impact or benefit.

---

### ⚙️ Technical Details

- **Current behavior:** What happens today without this feature?
- **Expected behavior:** What should happen once it's implemented?
- **Affected components:** Files or modules impacted (e.g., `src/conversion.rs`, `src/files.rs`, etc.)

---

### 💡 Implementation Proposal

Outline the technical plan or idea:

- Plugin logic (if applicable)
- Suggested file or directory structure
- Parameters or flags to be added
- External tools used (`ffmpeg`, `ffprobe`, etc.)

---

### ✅ Acceptance Criteria

- [ ] Feature works with `--input` for files and directories.
- [ ] Compatible with all existing core modules.
- [ ] Documentation and help updated.
- [ ] Error handling and logging integrated.

---

### 🚀 Usage Example

```console
convert_x265 --profile auto_profile --input "movie.mkv"
