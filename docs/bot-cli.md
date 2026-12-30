# Automating a résumé

To capture several bullets and links with a new entry, use a single [Library evidence request](cli.md#library-evidence-in-api-3). On failure, correct the rejected request and retry. After a successful write, keep the returned IDs and use updates for further changes.

Use a new directory with the platform CLI and its runtime together. Run the [demo](../README.md#build-a-demo-pdf-in-powershell) for a fictional library or seed one using [entry commands](cli.md#library-evidence-in-api-3). The following PowerShell example uses the demo variables `$cli`, `$db` and `$dir`.

```powershell
function Invoke-AblebaseRequest($command, $params) {
    $request = @{schema_version=3; command=$command; params=$params} | ConvertTo-Json -Depth 40 -Compress
    $response = $request | & $cli --db $db json | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0 -or -not $response.ok) { throw $response.error.message }
    return $response.result
}
$posting = Get-Content fixtures/demo/posting.txt -Raw
$review = Invoke-AblebaseRequest "resume.match" @{posting=$posting}
$ids = @($review.matched | ForEach-Object { $_.skill_id })
$draft = Invoke-AblebaseRequest "resume.build" @{posting=$posting; confirmed_skills=$ids}
$id = $draft.resume_id
$edit = @{op="rename"; label="Data engineering"}
$saved = Invoke-AblebaseRequest "resume.edit" @{resume_id=$id; expected_revision=$draft.revision; edits=@($edit)}
$issues = Invoke-AblebaseRequest "resume.review" @{resume_id=$id}
$issues.warnings
$issues.differences
$file = Join-Path $dir.FullName "review.docx"
$receipt = Invoke-AblebaseRequest "resume.export" @{resume_id=$id; format="docx"; path=$file}
if ($receipt.revision -ne $saved.revision -or (Get-FileHash $file).Hash -ne $receipt.sha256) { throw "Export mismatch" }
```

To review before saving, replace the direct build line with a [checked assembly](cli.md#review-a-draft-before-saving). Inspect the returned sections and page count before running the confirmation line. Repeat the preview if you change the inputs.

```powershell
$inputDraft = @{mode="automatic"; label="General application"; posting=$posting; confirmed_skills=$ids}
$proposal = Invoke-AblebaseRequest "resume.assemble" $inputDraft
$proposal.document.sections
$proposal.page_count
$draft = Invoke-AblebaseRequest "resume.assemble" ($inputDraft + @{confirm=$true; preview_id=$proposal.preview_id})
```

Use [saving draft evidence](cli.md#saving-draft-evidence-in-api-3) to preview a pending edit together with selected Library changes. Keep the pending IDs stable between preview and confirmation.

This example confirms all unambiguous matches. For a reviewed subset, filter the IDs before building. Persist the returned résumé ID and receipt. Reopen with `resume.get` and check the revision before the next edit. If a write fails, fetch the current state and reconcile changes before retrying. See [automation tests](../crates/ablebase-cli/tests/automation_loop.rs) for acknowledgment, refill and both export formats.
