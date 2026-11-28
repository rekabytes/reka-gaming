---
name: safe-writes
description: Prevent truncated or placeholder file writes. Apply whenever creating or rewriting a file larger than ~2 KB, and always verify what landed on disk.
---

# Safe writes: no truncated files

A real failure in this repo (2026-11-25): several large file writes landed on
disk as literal placeholder text like "[7.1 KB left out of older history]"
instead of the intended source. The build then failed or, worse, a test passed
against a stub. The file looked "written" in the tool result either way.

## Rules

1. Never trust a write result alone. After every write of a new or fully
   rewritten file, read back the first lines and check the size:

       head -5 path/to/file
       wc -c path/to/file

   The byte count must roughly match what you intended. A 34-byte "success"
   for a 7 KB component is a truncated write, not a write.

2. Scan for placeholder text before building. These strings must never exist
   in a source file:

       grep -rn "left out of older history\|KB left out\|truncated\]" crates/

   If found, the file is a stub. Rewrite it fully; do not patch around it.

3. Prefer bash heredoc or python for large files. When a direct file-write
   tool truncates, write through the shell instead:

       cat > path/to/file <<'EOF'
       ...full content...
       EOF

   Quoted EOF prevents shell interpolation. For content with tricky escaping
   (backslashes, unicode), use python with explicit encoding:

       python3 - <<'PY'
       open('path', 'w', encoding='utf-8').write(content)
       PY

4. Write big files in pieces. If a file is over ~8 KB, create it in sections
   (write the first half, append the second) and verify the joined result.
   Two verified halves beat one unverified whole.

5. Escaping trap: a literal backslash-u sequence (like \u00b7) inside a
   heredoc python string is written as TEXT, not as the character. Use real
   UTF-8 characters or chr(183). Verify with:

       grep -c 'u00b7' file   # must be 0

6. Verify the RUNNING artifact, not just the source. After a rebuild:

       curl -s http://localhost:50101/main.js | grep NEW_STRING

   or grep dist/. A green test suite does not prove the bundle contains the
   change; a truncated source file can still compile if it is valid stub code.

7. If a write tool reports the file "changed since the checkpoint" or an edit
   fails twice with the same outcome, stop retrying the same call. Read the
   current file from disk, then patch via python/sed against the actual bytes.

## Quick post-write checklist

- [ ] head of file shows real code, not a bracketed placeholder
- [ ] wc -c is in the expected range
- [ ] no "left out" / "truncated" strings anywhere in the tree
- [ ] build passes AND the built artifact contains a string only the new
      code produces
