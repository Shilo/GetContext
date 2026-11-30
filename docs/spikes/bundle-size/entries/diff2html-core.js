import { html } from 'diff2html';
import 'diff2html/bundles/css/diff2html.min.css';
document.body.innerHTML = html('diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\n+b\n', { outputFormat: 'side-by-side', matching: 'words' });