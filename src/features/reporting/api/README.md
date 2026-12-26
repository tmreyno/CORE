# CORE-FFX Report Module (Frontend)

Frontend report configuration and API bindings.

## Files

- `report.ts` - template lookup, JSON import and export, public API
- `contracts.ts` - input and output payloads
- `evidence.ts` - container conversion and evidence extraction
- `appendices.ts` and `artifactMetadata.ts` - appendix generation
- `assistant.ts` - narrative requests and provider availability
- `native.ts` - report generation, preview and history commands
- `generator.ts` - Report workflow helpers
- `types.ts` - Report schema definitions
- `index.ts` - Barrel exports

## Report Flow

```
UI Wizard -> Report Model -> Tauri Commands -> Rust Report Engine -> Output
```

## Output Formats (Backend)

- PDF (genpdf)
- DOCX (docx-rs)
- HTML
- Markdown
- Typst (optional build feature)

## Templates

Report templates are stored in `src-tauri/src/report/templates/`.

## AI Features

AI-assisted narrative generation is optional and requires the backend `ai-assistant` feature and provider configuration.
