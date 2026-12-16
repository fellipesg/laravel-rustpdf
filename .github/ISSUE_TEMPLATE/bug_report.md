---
name: Bug report
about: A document renders wrongly, a render fails, or the package misbehaves
title: ''
labels: bug
assignees: ''
---

**Versions**

- Package: <!-- composer show rustpdf/laravel-rustpdf -->
- htmlpdf: <!-- htmlpdf --version (both lines) -->
- PHP:
- Laravel:
- OS and architecture: <!-- e.g. Debian 12 amd64, macOS 15 arm64 -->
- How the binary was installed: <!-- Docker image (give the tag), `php artisan rustpdf:install-binary`, or built from source -->

**Minimal HTML**

<!-- The smallest HTML (and CSS) that shows the problem. Attach files for images or fonts it needs. -->

```html

```

**Options and code**

<!-- The Pdf::... calls, and the options you set (setPaper, setOption(s), config/rustpdf.php values). -->

```php

```

**Expected**

<!-- What you expected. Please attach a screenshot of the same HTML in Chrome. -->

**Actual**

<!-- What you got: attach the PDF or a screenshot. -->

**Warnings and errors**

<!-- Output of $pdf->getWarnings(), or the exception message. Write "none" if there were none. -->

```

```
