// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

import { describe, expect, it } from "vitest";
import {
  buildProjectDbEvidenceAppendices,
  type ProjectDbReportEvidence,
} from "../report";

function makeEvidence(): ProjectDbReportEvidence {
  return {
    evidenceItems: [],
    hashRecords: [],
    hashAlgorithmSummaries: [
      {
        algorithm: "SHA256",
        algorithmLabel: "SHA-256",
        count: 2,
        evidenceFileCount: 1,
        sourceCount: 2,
        latestComputedAt: "2026-02-16T10:00:00Z",
      },
    ],
    verificationResultSummaries: [
      {
        result: "match",
        count: 1,
        hashCount: 1,
        latestVerifiedAt: "2026-02-16T10:01:00Z",
      },
    ],
    artifacts: [],
    artifactSummaries: [
      {
        id: "artifact-1",
        sourceId: "ad1:/case/logical.ad1:/docs/a.txt",
        name: "a.txt",
        category: "text",
        typeDescription: "Plain Text",
        size: 42,
        sizeDisplay: "42 bytes",
        confidence: "high",
        isText: true,
        metadata: {
          "image.dimensions": "4032x3024",
          "exif.make": "CORE",
          "exif.model": "Camera 1",
          "exif.dateTimeOriginal": "2026:02:16 10:01:00",
          "gps.latitude": "37.774900",
          "gps.longitude": "-122.419400",
          "indicators.emailCount": "1",
          "indicators.emails": "admin@example.com",
        },
        extractor: "core-artifact-extractor",
        extractedAt: "2026-02-16T10:02:00Z",
      },
      {
        id: "artifact-2",
        sourceId: "ad1:/case/logical.ad1:/mail/message.eml",
        name: "message.eml",
        category: "email",
        typeDescription: "Email Message",
        size: 512,
        sizeDisplay: "512 bytes",
        confidence: "medium",
        isText: true,
        metadata: {
          "email.from": "Alice <alice@example.com>",
          "email.to": "Bob <bob@example.com>",
          "email.subject": "Quarterly update",
          "email.messageId": "<msg-1@example.com>",
          "email.attachmentCount": "1",
          "email.attachmentNames": "invoice.pdf",
        },
        extractor: "core-artifact-extractor",
        extractedAt: "2026-02-16T10:02:30Z",
      },
      {
        id: "artifact-3",
        sourceId:
          "ad1:/case/logical.ad1:/Library/LaunchAgents/com.core.ffx.agent.plist",
        name: "com.core.ffx.agent.plist",
        category: "config",
        typeDescription: "Apple Property List",
        size: 384,
        sizeDisplay: "384 bytes",
        confidence: "medium",
        isText: true,
        metadata: {
          "plist.format": "xml",
          "plist.rootType": "dictionary",
          "plist.topLevelKeys": "4",
          "plist.Label": "com.core.ffx.agent",
          "plist.ProgramArguments": "/usr/bin/core-ffx scan",
        },
        extractor: "core-artifact-extractor",
        extractedAt: "2026-02-16T10:02:45Z",
      },
      {
        id: "artifact-4",
        sourceId: "ad1:/case/logical.ad1:/Windows/System32/config/SAM",
        name: "SAM",
        category: "system",
        typeDescription: "Windows Registry Hive",
        size: 4096,
        sizeDisplay: "4 KB",
        confidence: "high",
        isText: false,
        metadata: {
          "registry.version": "1.5",
          "registry.dirty": "true",
          "registry.lastWriteTime": "1970-01-01T00:00:00Z",
          "registry.hiveBinsDataSize": "4096",
          "registry.path": "\\SystemRoot\\System32\\Config\\SAM",
        },
        extractor: "core-artifact-extractor",
        extractedAt: "2026-02-16T10:03:00Z",
      },
      {
        id: "artifact-5",
        sourceId: "e01:/case/disk.E01:/sys/class/dmi/id/product_serial",
        name: "product_serial",
        category: "systeminfo",
        typeDescription: "Linux DMI System Information",
        size: 8,
        sizeDisplay: "8 B",
        confidence: "medium",
        isText: true,
        metadata: {
          "system.osFamily": "linux",
          "system.manufacturer": "Dell Inc.",
          "system.model": "Precision 5680",
          "system.serialNumber": "ABC1234",
          "system.hardwareUuid": "00112233-4455-6677-8899-aabbccddeeff",
          "system.osName": "Ubuntu",
          "system.osVersion": "24.04",
        },
        extractor: "core-artifact-extractor",
        extractedAt: "2026-02-16T10:03:30Z",
      },
      {
        id: "artifact-6",
        sourceId: "e01:/case/disk.E01:/Windows/System32/config/SOFTWARE",
        name: "SOFTWARE",
        category: "systeminfo",
        typeDescription: "Windows Registry Hive",
        size: 65536,
        sizeDisplay: "64 KB",
        confidence: "high",
        isText: false,
        metadata: {
          "system.osName": "Windows 11 Pro",
          "system.osDisplayVersion": "24H2",
          "system.osBuild": "26100",
          "system.productId": "00330-80000-00000-AA000",
          "system.registeredOwner": "Case Lab",
          "system.oemManufacturer": "Dell Inc.",
          "system.oemModel": "Precision 5680",
          "system.activeComputerName": "DESKTOP-CASE01",
        },
        extractor: "core-artifact-extractor",
        extractedAt: "2026-02-16T10:03:45Z",
      },
      {
        id: "artifact-7",
        sourceId: "e01:/case/mac.E01:/SystemProfiler/SPHardwareDataType.plist",
        name: "SPHardwareDataType.plist",
        category: "systeminfo",
        typeDescription: "macOS Hardware Identity",
        size: 2048,
        sizeDisplay: "2 KB",
        confidence: "medium",
        isText: false,
        metadata: {
          "system.osFamily": "macos",
          "system.model": "MacBook Pro",
          "system.modelIdentifier": "MacBookPro18,3",
          "system.serialNumber": "C02TEST12345",
          "system.hardwareUuid": "00000000-1111-2222-3333-444444444444",
          "system.bootRomVersion": "11881.120.56",
          "system.smcVersion": "1.0f0",
          "system.cpuType": "Apple M1 Pro",
        },
        extractor: "core-artifact-extractor",
        extractedAt: "2026-02-16T10:03:48Z",
      },
      {
        id: "artifact-8",
        sourceId:
          "e01:/case/disk.E01:/Windows/System32/drivers/contosoflt.sys",
        name: "contosoflt.sys",
        category: "system",
        typeDescription: "Windows File system minifilter driver",
        size: 131072,
        sizeDisplay: "128 KB",
        confidence: "high",
        isText: false,
        metadata: {
          "binary.analysisStatus": "parsed",
          "binary.format": "PE64",
          "binary.architecture": "x86_64",
          "binary.importLibraries": "fltmgr.sys; ntoskrnl.exe",
          "binary.exports": "DriverEntry",
          "pe.isDriver": "true",
          "pe.driverType": "File system minifilter driver",
          "pe.driverServiceNames": "contosoflt",
          "pe.driverRegistryPaths":
            "Registry\\Machine\\System\\CurrentControlSet\\Services\\contosoflt",
          "pe.driverPdbPaths":
            "C:\\agent\\_work\\drivers\\contosoflt\\objfre\\amd64\\contosoflt.pdb",
          "pe.version.CompanyName": "Contoso Driver Labs",
          "pe.version.OriginalFilename": "contosoflt.sys",
        },
        extractor: "core-artifact-extractor",
        extractedAt: "2026-02-16T10:03:50Z",
      },
      {
        id: "artifact-9",
        sourceId: "e01:/case/linux.E01:/lib/modules/6.8.0/kernel/drivers/net/coretap.ko",
        name: "coretap.ko",
        category: "system",
        typeDescription: "Linux Kernel Module",
        size: 98304,
        sizeDisplay: "96 KB",
        confidence: "high",
        isText: false,
        metadata: {
          "binary.analysisStatus": "parsed",
          "binary.format": "ELF64",
          "binary.architecture": "x86_64",
          "linux.moduleDetected": "true",
          "linux.moduleNames": "coretap",
          "linux.moduleVersions": "1.2.3",
          "linux.moduleVermagic": "6.8.0 SMP mod_unload",
          "linux.moduleLicenses": "GPL",
          "linux.moduleDependencies": "cfg80211; rfkill",
          "linux.moduleDescriptions": "CORE packet capture tap",
        },
        extractor: "core-artifact-extractor",
        extractedAt: "2026-02-16T10:03:55Z",
      },
      {
        id: "artifact-10",
        sourceId: "ad1:/case/logical.ad1:/mobile/history.sqlite",
        name: "history.sqlite",
        category: "database",
        typeDescription: "SQLite Database",
        size: 8192,
        sizeDisplay: "8 KB",
        confidence: "high",
        isText: false,
        metadata: {
          "sqlite.pageSize": "4096",
          "sqlite.pageCount": "2",
          "sqlite.tableCount": "2",
          "sqlite.viewCount": "1",
          "sqlite.totalRows": "3",
          "sqlite.tableNames": "contacts, logs",
        },
        extractor: "core-artifact-extractor",
        extractedAt: "2026-02-16T10:03:30Z",
      },
    ],
    artifactCategories: [{ category: "text", count: 1 }],
    artifactEvidenceSummaries: [],
    artifactExtractorSummaries: [
      {
        extractor: "core-artifact-extractor",
        count: 1,
        totalSize: 42,
        totalSizeDisplay: "42 bytes",
        textCount: 1,
        categoryCount: 1,
        evidenceFileCount: 1,
        latestExtractedAt: "2026-02-16T10:02:00Z",
      },
    ],
    sourceAnalyses: [],
    sourceAnalysisSummaries: [
      {
        id: "analysis-1",
        sourceId: "ad1:/case/logical.ad1:/docs/a.txt",
        totalSize: 42,
        totalSizeDisplay: "42 bytes",
        offset: 0,
        bytesAnalyzed: 42,
        bytesAnalyzedDisplay: "42 bytes",
        magicHex: "25 50 44 46",
        signatureCount: 1,
        primarySignature: "PDF Document",
        primaryMimeType: "application/pdf",
        primaryCategory: "document",
        entropy: 4.25,
        printableRatio: 0.75,
        isLikelyText: true,
        indicators: [
          {
            indicatorType: "email",
            value: "admin@example.com",
            offset: 24,
            length: 17,
            confidence: "medium",
          },
        ],
        indicatorCount: 1,
        analyzedAt: "2026-02-16T10:03:00Z",
        analyzer: "core-source-analysis",
      },
    ],
    sourceAnalysisCategorySummaries: [
      {
        category: "document",
        count: 1,
        evidenceFileCount: 1,
        avgEntropy: 4.25,
        textLikeCount: 1,
        latestAnalyzedAt: "2026-02-16T10:03:00Z",
      },
    ],
    annotations: [
      {
        id: "ann-1",
        filePath: "ad1:/case/logical.ad1:/docs/a.txt",
        containerPath: "/case/logical.ad1",
        annotationType: "hex-magic",
        offsetStart: 0,
        offsetEnd: 16,
        lineStart: null,
        lineEnd: null,
        label: "Magic Bytes",
        content: "Initial signature bytes: 25 50 44 46",
        color: "#38bdf8",
        createdBy: "hex-viewer",
        createdAt: "2026-02-16T10:04:00Z",
        modifiedAt: "2026-02-16T10:04:00Z",
      },
      {
        id: "ann-2",
        filePath: "ad1:/case/logical.ad1:/docs/a.txt",
        containerPath: "/case/logical.ad1",
        annotationType: "hex-source-indicator",
        offsetStart: 24,
        offsetEnd: 41,
        lineStart: null,
        lineEnd: null,
        label: "Email Indicator",
        content: "Type: email\nValue: admin@example.com\nConfidence: medium",
        color: "#06b6d4",
        createdBy: "hex-viewer",
        createdAt: "2026-02-16T10:04:30Z",
        modifiedAt: "2026-02-16T10:04:30Z",
      },
    ],
  };
}

describe("buildProjectDbEvidenceAppendices", () => {
  it("qualifies embedded signature hits without altering the original annotation", () => {
    const evidence = makeEvidence();
    const appendix = () => buildProjectDbEvidenceAppendices(evidence)[3].content;
    expect(appendix()).not.toContain("embedded signature marks a byte pattern");
    const annotation = evidence.annotations[0];
    annotation.annotationType = "hex-embedded-signature";
    annotation.label = "Embedded Signature: DOS/Windows Executable";
    annotation.content = "Confidence: high\nMagic: 4D 5A";
    const before = { ...annotation };
    expect(appendix()).toContain("Confirm the file structure separately");
    expect(appendix()).toContain("Confidence: high&#10;Magic: 4D 5A");
    expect(annotation).toEqual(before);
  });

  it("distinguishes verified comparisons from undated imported hashes", () => {
    const evidence = makeEvidence();
    const epoch = "1970-01-01T00:00:00.000Z";
    evidence.hashAlgorithmSummaries[0].latestComputedAt = epoch;
    const hash = { item: "Disk.E01", algorithm: "MD5", value: "a".repeat(32) };
    evidence.hashRecords = [
      { ...hash, computed_at: epoch },
      { ...hash, computed_at: "2026-12-25T00:00:00Z", verified: true },
      { ...hash, computed_at: "2026-12-26T00:00:00Z", verified: false },
    ];
    const summary = buildProjectDbEvidenceAppendices(evidence)[0].content;
    expect(summary).not.toContain("1970");
    expect(summary).toContain("Not recorded | Not recorded");
    expect(summary).toContain("2026-12-25T00:00:00Z | Match");
    expect(summary).toContain("2026-12-26T00:00:00Z | Mismatch");
  });

  it("builds hash, artifact, source analysis, and annotation appendices", () => {
    const appendices = buildProjectDbEvidenceAppendices(makeEvidence());

    expect(appendices).toHaveLength(4);
    expect(appendices[0].appendix_id).toBe("A");
    expect(appendices[0].title).toBe("Project Hash and Verification Summary");
    expect(appendices[0].content).toContain("SHA-256");
    expect(appendices[1].content).toContain("core-artifact-extractor");
    expect(appendices[1].content).toContain("dimensions: 4032x3024");
    expect(appendices[1].content).toContain("make: CORE");
    expect(appendices[1].content).toContain("emails: 1");
    expect(appendices[1].content).toContain("subject: Quarterly update");
    expect(appendices[1].content).toContain("attachments: 1");
    expect(appendices[1].content).toContain("label: com.core.ffx.agent");
    expect(appendices[1].content).toContain("registry: 1.5");
    expect(appendices[1].content).toContain("manufacturer: Dell Inc.");
    expect(appendices[1].content).toContain("serial: ABC1234");
    expect(appendices[1].content).toContain("OS: Windows 11 Pro");
    expect(appendices[1].content).toContain("product id: 00330-80000-00000-AA000");
    expect(appendices[1].content).toContain("model: MacBook Pro");
    expect(appendices[1].content).toContain("model id: MacBookPro18,3");
    expect(appendices[1].content).toContain("serial: C02TEST12345");
    expect(appendices[1].content).toContain("format: PE64");
    expect(appendices[1].content).toContain("imports: fltmgr.sys; ntoskrnl.exe");
    expect(appendices[1].content).toContain("driver: true");
    expect(appendices[1].content).toContain("module: true");
    expect(appendices[1].content).toContain("module names: coretap");
    expect(appendices[1].content).toContain("vermagic: 6.8.0 SMP mod_unload");
    expect(appendices[1].content).toContain("tables: 2");
    expect(appendices[2].content).toContain("PDF Document");
    expect(appendices[2].content).toContain("admin@example.com");
    expect(appendices[2].content).toContain("75.0%");
    expect(appendices[3].title).toBe("Hex Review and Annotation Findings");
    expect(appendices[3].content).toContain("hex-magic");
    expect(appendices[3].content).toContain("hex-source-indicator");
    expect(appendices[3].content).toContain("admin@example.com");
    expect(appendices[3].content).toContain("0x0-0x10");
  });

  function identityArtifact(): ProjectDbReportEvidence["artifacts"][number] {
    return {
      id: "system-artifact-1",
      evidenceFileId: "/case/disk.E01",
      sourceId: "e01:/case/disk.E01:/Windows/System32/config/SOFTWARE",
      sourceRefJson: JSON.stringify({
        kind: "vfsEntry",
        containerPath: "/case/disk.E01",
        entryPath: "/Windows/System32/config/SOFTWARE",
        containerType: "e01",
      }),
      name: "SOFTWARE",
      extension: null,
      size: 65536,
      mimeType: null,
      typeDescription: "Windows Registry Hive",
      category: "systeminfo",
      confidence: "high",
      isText: false,
      contentPreview: null,
      metadataJson: JSON.stringify({
        "system.manufacturer": "Dell Inc.",
        "system.model": "Precision 5680",
        "system.serialNumber": "ABC1234",
        "system.activeComputerName": "DESKTOP-CASE01",
        "system.osName": "Windows 11 Pro",
        "system.localUsers": "terry; admin",
        "system.driveLetters": "C:",
      }),
      extractedAt: "2026-07-06T10:00:00Z",
      extractor: "test-system-identity",
    };
  }

  it("adds a dedicated system identity appendix when extracted records are available", () => {
    const evidence = makeEvidence();
    evidence.artifacts = [identityArtifact()];

    const appendices = buildProjectDbEvidenceAppendices(evidence);

    expect(appendices).toHaveLength(5);
    expect(appendices[2].title).toBe("System Identity Summary");
    expect(appendices[2].content).toContain("System identity extraction found 1 artifact");
    expect(appendices[2].content).toContain("## Evidence: /case/disk.E01");
    expect(appendices[2].content).toContain("### Source: e01:/case/disk.E01:/Windows/System32/config/SOFTWARE");
    expect(appendices[2].content).toContain("| Serial Number | ABC1234 | 1 |");
    expect(appendices[2].content).toContain("| Active Computer Name | DESKTOP-CASE01 | 1 |");
  });

  it("uses the dedicated identity sample without duplicating records in the general sample", () => {
    const evidence = makeEvidence();
    const recent = identityArtifact();
    evidence.artifacts = [recent];
    evidence.systemIdentityArtifacts = [
      recent,
      {
        ...recent,
        id: "older",
        sourceId: "/case/disk.E01:/etc/os-release",
        metadataJson: JSON.stringify({ "system.osName": "Older OS" }),
      },
    ];
    evidence.artifactCategories = [
      { category: "text", count: 9999 },
      { category: "systeminfo", count: 2 },
    ];
    const appendices = buildProjectDbEvidenceAppendices(evidence);
    const identity = appendices.find((item) => item.title === "System Identity Summary")!.content;
    expect(identity).toContain("Older OS");
    expect(identity).toContain("found 2 artifact(s)");
    expect(identity).not.toContain("Partial identity report");
    expect(appendices[1].content).toContain("of 10001 records");
    expect(appendices[1].content).toContain("omitted due to the report limit");
  });

  it("discloses omissions even if the independent identity sample is also limited", () => {
    const evidence = makeEvidence();
    evidence.systemIdentityArtifacts = [identityArtifact()];
    evidence.artifactCategories = [{ category: "systeminfo", count: 10001 }];
    const appendices = buildProjectDbEvidenceAppendices(evidence);
    const identity = appendices.find((item) => item.title === "System Identity Summary")!.content;
    expect(identity).toContain("Showing 1 of 10001 identity artifacts");
    expect(identity).toContain("10000 omitted due to the report limit");
    expect(identity).toContain("ABC1234");
  });

  it("returns no appendices for empty project DB evidence", () => {
    const empty = makeEvidence();
    empty.hashAlgorithmSummaries = [];
    empty.verificationResultSummaries = [];
    empty.artifactSummaries = [];
    empty.artifactCategories = [];
    empty.artifactExtractorSummaries = [];
    empty.sourceAnalysisSummaries = [];
    empty.sourceAnalysisCategorySummaries = [];
    empty.annotations = [];

    expect(buildProjectDbEvidenceAppendices(empty)).toEqual([]);
  });
});

it("keeps source fields in one row and places coverage warnings before preview limits", () => {
  const evidence = makeEvidence();
  const row = evidence.artifactSummaries[0];
  row.sourceId = "disk.E01:/path|one\nother";
  row.metadata = {
    ...row.metadata, "evtx.status": "partial", "evtx.reason": "dirty|chunk",
    "evtx.recordCount": "43", "evtx.sampleCount": "3",
  };
  const body = buildProjectDbEvidenceAppendices(evidence)[1].content;
  expect(body).toContain("event log coverage: partial");
  expect(body).toContain("physical records: 43");
  expect(body).toContain("dirty&#124;chunk");
  expect(body).toContain("disk.E01:/path&#124;one&#10;other");
});

it("keeps hashes, source indicators and multiline annotations inside their table cells", () => {
  const evidence = makeEvidence();
  evidence.hashRecords = [{ item: "A|B", algorithm: "MD5", value: "a".repeat(32), computed_at: "2026-12-25T00:00:00Z" }];
  evidence.sourceAnalysisSummaries[0].indicators![0].value = "user|name\r\n<source>";
  evidence.annotations[0].content = "First\n| extra row |";
  const sections = buildProjectDbEvidenceAppendices(evidence);
  expect(sections[0].content).toContain("A&#124;B");
  expect(sections[2].content).toContain("user&#124;name&#10;&lt;source&gt;");
  expect(sections[3].content).toContain("First&#10;&#124; extra row &#124;");
});
