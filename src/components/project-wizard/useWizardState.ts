// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

/**
 * useWizardState — All state and async logic for the Project Setup Wizard.
 *
 * Owns 30+ signals, auto-discovery, browse handlers, hash loading,
 * and finalization. The main component just composes JSX around this hook.
 */

import { createSignal, createEffect, createMemo, on, onCleanup, type Accessor, type Setter } from "solid-js";
import { open } from "@tauri-apps/plugin-dialog";
import { findCaseDocuments } from "../../discovery";
import { invoke } from "@tauri-apps/api/core";
import { logger } from "../../utils/logger";
import { getBasename, joinPath } from "../../utils/pathUtils";
import { checkPathWritable } from "../../api/drives";
import type { ProcessedDatabase } from "../../types/processed";
import type { StoredHash } from "../../types";
import type { ProjectLocations, ProjectSetupWizardProps } from "./types";
import { isAcquireEdition } from "../../utils/edition";
import { isTauri } from "../../utils/platform";
import caseFolderTemplate from "../../templates/project/case-folder-template.json";
import acquireFolderTemplate from "../../templates/project/acquire-folder-template.json";

const log = logger.scope("Wizard");
const BROWSER_FOLDER_PICKER_MESSAGE =
  "Folder selection is available in the desktop app. In browser preview, use Open Project to load a .cffx file.";
const BROWSER_DISCOVERY_MESSAGE =
  "Project folder scanning is available in the desktop app. In browser preview, use Open Project to load a .cffx file.";
const absoluteFolder = (path: string) => /^(?:\/|[A-Za-z]:[\\/]|\\\\)/.test(path);

export interface HashLoadingProgress {
  current: number;
  total: number;
  currentFile: string;
  hashCount: number;
}

export interface WizardState {
  // Step navigation
  step: Accessor<number>;
  setStep: Setter<number>;
  useRecommendedFolders: () => Promise<void>;

  // Names
  projectName: Accessor<string>;
  setProjectName: Setter<string>;
  ownerName: Accessor<string>;
  setOwnerName: Setter<string>;
  caseNumber: Accessor<string>;
  setCaseNumber: Setter<string>;
  caseName: Accessor<string>;
  setCaseName: Setter<string>;

  // Paths
  effectiveProjectRoot: Accessor<string>;
  evidencePath: Accessor<string>;
  setEvidencePath: (path: string) => void;
  needsEvidenceScan: Accessor<boolean>;
  processedDbPath: Accessor<string>;
  setProcessedDbPath: (path: string) => void;
  caseDocumentsPath: Accessor<string>;
  setCaseDocumentsPath: (path: string) => void;
  exportsPath: Accessor<string>;
  setExportsPath: Setter<string>;

  // Options
  loadStoredHashes: Accessor<boolean>;
  setLoadStoredHashes: Setter<boolean>;

  // Discovery results
  discoveredEvidence: Accessor<string[]>;
  discoveredDatabases: Accessor<ProcessedDatabase[]>;
  discoveredCaseDocCount: Accessor<number>;
  discoverCaseDocuments: (path: string) => Promise<void>;

  // Scanning
  scanning: Accessor<boolean>;
  scanMessage: Accessor<string>;
  error: Accessor<string | null>;
  setError: Setter<string | null>;

  // Suggested path chips
  suggestedEvidence: Accessor<string[]>;
  suggestedProcessed: Accessor<string[]>;
  suggestedCaseDocs: Accessor<string[]>;
  evidenceChips: Accessor<string[]>;
  processedChips: Accessor<string[]>;
  caseDocsChips: Accessor<string[]>;

  // Derived
  showHashLoadingStep: Accessor<boolean>;
  hashProgressPercent: Accessor<number>;
  evidenceCount: Accessor<number>;
  databaseCount: Accessor<number>;

  // Hash loading
  hashLoadingProgress: Accessor<HashLoadingProgress>;
  loadedStoredHashes: Accessor<Map<string, StoredHash[]>>;

  // Actions
  browseProjectRoot: () => Promise<void>;
  useProjectRoot: (path: string) => Promise<void>;
  browseAndCreateTemplate: (name: string, examiner: string) => Promise<void>;
  createBrowserPreviewProject: () => void;
  browseEvidence: () => Promise<void>;
  browseProcessed: () => Promise<void>;
  browseCaseDocs: () => Promise<void>;
  discoverEvidence: (path: string) => Promise<string[]>;
  discoverDatabases: (path: string) => Promise<ProcessedDatabase[]>;
  handleContinue: () => void;
  handleSkip: () => void;
  cancelHashLoading: () => void;
}

export function useWizardState(props: ProjectSetupWizardProps): WizardState {
  // Local project root (allows selection if props.projectRoot is empty)
  const [localProjectRoot, setLocalProjectRoot] = createSignal("");

  const [projectName, setProjectName] = createSignal("");
  const [ownerName, setOwnerName] = createSignal("");
  const [caseNumber, setCaseNumber] = createSignal("");
  const [caseName, setCaseName] = createSignal("");

  const effectiveProjectRoot = createMemo(() => localProjectRoot() || props.projectRoot);

  // Step: -1 = select folder, 0 = scanning, 1 = configure, 2 = load hashes
  const [step, setStep] = createSignal(0);

  const [evidencePath, setEvidencePathValue] = createSignal("");
  const [processedDbPath, setProcessedDbPathValue] = createSignal("");
  const [caseDocumentsPath, setCaseDocumentsPathValue] = createSignal("");
  const [exportsPath, setExportsPath] = createSignal("");

  const [loadStoredHashes, setLoadStoredHashes] = createSignal(true);

  const [discoveredEvidence, setDiscoveredEvidence] = createSignal<string[]>([]);
  const [discoveredDatabases, setDiscoveredDatabases] = createSignal<ProcessedDatabase[]>([]);

  const [scanningFolders, setScanning] = createSignal(false);
  const [scanningEvidence, setScanningEvidence] = createSignal(false);
  const [scanningDatabases, setScanningDatabases] = createSignal(false);
  const [scanningDocuments, setScanningDocuments] = createSignal(false);
  const scanning = () => scanningFolders() || scanningEvidence() || scanningDatabases() || scanningDocuments();
  const [scanMessage, setScanMessage] = createSignal("Scanning project directory...");
  const [error, setError] = createSignal<string | null>(null);

  const [suggestedEvidence, setSuggestedEvidence] = createSignal<string[]>([]);
  const [suggestedProcessed, setSuggestedProcessed] = createSignal<string[]>([]);
  const [suggestedCaseDocs, setSuggestedCaseDocs] = createSignal<string[]>([]);

  const [discoveredCaseDocCount, setDiscoveredCaseDocCount] = createSignal(0);
  const [discoveryStarted, setDiscoveryStarted] = createSignal(false);

  const [hashLoadingProgress, setHashLoadingProgress] = createSignal<HashLoadingProgress>({
    current: 0,
    total: 0,
    currentFile: "",
    hashCount: 0,
  });
  const [loadedStoredHashes, setLoadedStoredHashes] = createSignal<Map<string, StoredHash[]>>(
    new Map(),
  );
  // The native read may finish after Skip, closing the wizard, or starting another case.
  let activeHashLoad: Map<string, StoredHash[]> | undefined;

  // A native discovery can finish after the folder changes, even when the user
  // has since typed the original path again. Bind results to a single request.
  let setupId = 0;
  let evidenceId = 0;
  let databaseId = 0;
  let documentsId = 0;
  const [scannedPath, setScannedPath] = createSignal<string>();
  const needsEvidenceScan = () => isTauri && scannedPath() !== evidencePath();
  const invalidateEvidence = () => {
    ++evidenceId;
    activeHashLoad = undefined;
    setLoadedStoredHashes(new Map());
    setScannedPath(undefined);
    setDiscoveredEvidence([]);
    setScanningEvidence(false);
  };
  const setEvidencePath = (path: string) => {
    if (path === evidencePath()) return;
    invalidateEvidence();
    setEvidencePathValue(path);
    setError(null);
  };
  const setProcessedDbPath = (path: string) => {
    if (path === processedDbPath()) return;
    ++databaseId;
    setProcessedDbPathValue(path);
    setDiscoveredDatabases([]);
    setScanningDatabases(false);
  };
  const setCaseDocumentsPath = (path: string) => {
    if (path === caseDocumentsPath()) return;
    ++documentsId;
    setCaseDocumentsPathValue(path);
    setDiscoveredCaseDocCount(0);
    setScanningDocuments(false);
  };
  onCleanup(() => {
    ++documentsId;
    ++setupId;
    ++evidenceId;
    ++databaseId;
    activeHashLoad = undefined;
  });

  // ── Derived memos ───────────────────────────────────────────────────────

  const showHashLoadingStep = createMemo(
    () => loadStoredHashes() && discoveredEvidence().length > 0,
  );
  const hashProgressPercent = createMemo(() => {
    const progress = hashLoadingProgress();
    return progress.total > 0 ? (progress.current / progress.total) * 100 : 0;
  });
  const evidenceCount = createMemo(() => discoveredEvidence().length);
  const databaseCount = createMemo(() => discoveredDatabases().length);
  const evidenceChips = createMemo(() => suggestedEvidence().slice(0, 3));
  const processedChips = createMemo(() => suggestedProcessed().slice(0, 3));
  const caseDocsChips = createMemo(() => suggestedCaseDocs().slice(0, 3));

  // ── Discovery ───────────────────────────────────────────────────────────

  const discoverEvidence = async (path: string): Promise<string[]> => {
    invalidateEvidence();
    setEvidencePathValue(path);
    if (!isTauri) {
      setError(BROWSER_DISCOVERY_MESSAGE);
      return [];
    }
    if (!absoluteFolder(path)) {
      setError("Enter the full path to an evidence folder.");
      return [];
    }

    const request = evidenceId;
    setError(null);
    setScanningEvidence(true);
    try {
      log.debug(" Discovering evidence files in:", path);
      const files = await invoke<string[]>("discover_evidence_files", {
        dirPath: path,
        recursive: true,
      });
      if (request !== evidenceId) return [];
      log.debug(" Found evidence files:", files.length);
      setDiscoveredEvidence(files);
      setScannedPath(path);
      return files;
    } catch (err) {
      if (request !== evidenceId) return [];
      log.warn("Failed to discover evidence:", err);
      setError("Evidence scan failed. " + String(err));
      return [];
    } finally {
      if (request === evidenceId) setScanningEvidence(false);
    }
  };

  const discoverDatabases = async (path: string): Promise<ProcessedDatabase[]> => {
    setProcessedDbPath(path);
    const request = ++databaseId;
    setDiscoveredDatabases([]);
    if (!isTauri) {
      setError(BROWSER_DISCOVERY_MESSAGE);
      return [];
    }
    if (!path) return [];
    if (!absoluteFolder(path)) {
      setError("Enter the full path to a processed database folder.");
      return [];
    }

    setScanningDatabases(true);
    try {
      log.debug(" Discovering processed databases in:", path);
      const dbs = await invoke<ProcessedDatabase[]>("scan_for_processed_databases", {
        dirPath: path,
      });
      if (request !== databaseId) return [];
      log.debug(" Found processed databases:", dbs.length);
      setDiscoveredDatabases(dbs);
      return dbs;
    } catch (err) {
      if (request !== databaseId) return [];
      log.warn("Failed to discover processed databases:", err);
      return [];
    } finally {
      if (request === databaseId) setScanningDatabases(false);
    }
  };

  const discoverCaseDocuments = async (path: string) => {
    setCaseDocumentsPath(path);
    const request = ++documentsId;
    setDiscoveredCaseDocCount(0);
    if (!isTauri || !absoluteFolder(path)) return;
    setScanningDocuments(true);
    try {
      const docs = await findCaseDocuments(path);
      if (request === documentsId && Array.isArray(docs)) setDiscoveredCaseDocCount(docs.length);
    } catch (err) {
      if (request === documentsId) log.warn("Failed to discover case documents:", err);
    } finally {
      if (request === documentsId) setScanningDocuments(false);
    }
  };

  const startAutoDiscovery = async (projectRoot: string) => {
    const current = ++setupId;
    invalidateEvidence();
    log.debug(" Starting auto-discovery for:", projectRoot);
    setStep(0);
    setScanning(true);
    setError(null);
    setScanMessage("Looking for common directory structures...");

    if (!isTauri) {
      setEvidencePath(projectRoot);
      setError(BROWSER_DISCOVERY_MESSAGE);
      setProcessedDbPath(projectRoot);
      setCaseDocumentsPath(projectRoot);
      setSuggestedEvidence([projectRoot]);
      setSuggestedProcessed([projectRoot]);
      setSuggestedCaseDocs([projectRoot]);
      setDiscoveredEvidence([]);
      setDiscoveredDatabases([]);
      setDiscoveredCaseDocCount(0);
      setStep(1);
      setScanning(false);
      return;
    }

    try {
      const commonEvidencePaths = [
        "1.Evidence",
        "Evidence",
        "evidence",
        "Images",
        "Forensic Images",
        "Source",
      ];
      const commonProcessedPaths = [
        "2.Processed",
        "2.Processed.Database",
        "Processed",
        "processed",
        "AXIOM",
        "Cellebrite",
        "Exports",
        "Analysis",
      ];
      const commonCaseDocPaths = [
        "4.Case.Documents",
        "4.CaseDocs",
        "4.CaseDocuments",
        "4.Case Docs",
        "4.Case Documents",
        "Case.Documents",
        "Case Documents",
        "CaseDocuments",
        "CaseDocs",
        "Case Docs",
        "Documents",
        "Paperwork",
        "Forms",
        "COC",
        "Chain of Custody",
      ];

      const evidenceMatches: string[] = [];
      const processedMatches: string[] = [];
      const caseDocMatches: string[] = [];

      setScanMessage("Checking for evidence directories...");
      for (const subdir of commonEvidencePaths) {
        if (current !== setupId) return;
        const testPath = joinPath(projectRoot, subdir);
        try {
          const exists = await invoke<boolean>("path_exists", { path: testPath });
          if (exists) {
            const isDir = await invoke<boolean>("path_is_directory", { path: testPath });
            if (isDir) evidenceMatches.push(testPath);
          }
        } catch (e) {
          log.warn("Error checking path:", testPath, e);
        }
      }
      evidenceMatches.push(projectRoot);

      // Skip processed DB and case documents scanning in Acquire edition
      if (!isAcquireEdition()) {
        setScanMessage("Checking for processed database directories...");
        for (const subdir of commonProcessedPaths) {
          if (current !== setupId) return;
          const testPath = joinPath(projectRoot, subdir);
          try {
            const exists = await invoke<boolean>("path_exists", { path: testPath });
            if (exists) {
              const isDir = await invoke<boolean>("path_is_directory", { path: testPath });
              if (isDir) processedMatches.push(testPath);
            }
          } catch (e) {
            log.warn("Error checking processed path:", testPath, e);
          }
        }
        processedMatches.push(projectRoot);

        setScanMessage("Checking for case document directories...");
        for (const subdir of commonCaseDocPaths) {
          if (current !== setupId) return;
          const testPath = joinPath(projectRoot, subdir);
          try {
            const exists = await invoke<boolean>("path_exists", { path: testPath });
            if (exists) {
              const isDir = await invoke<boolean>("path_is_directory", { path: testPath });
              if (isDir) caseDocMatches.push(testPath);
            }
          } catch (e) {
            log.warn("Error checking case doc path:", testPath, e);
          }
        }
        caseDocMatches.push(projectRoot);
      } else {
        processedMatches.push(projectRoot);
        caseDocMatches.push(projectRoot);
      }

      if (current !== setupId) return;
      setSuggestedEvidence(evidenceMatches);
      setSuggestedProcessed(processedMatches);
      setSuggestedCaseDocs(caseDocMatches);

      const defaultEvidence = evidenceMatches[0] || projectRoot;
      const defaultProcessed = processedMatches[0] || projectRoot;
      const defaultCaseDocs = caseDocMatches[0] || projectRoot;

      setEvidencePath(defaultEvidence);
      setProcessedDbPath(defaultProcessed);
      setCaseDocumentsPath(defaultCaseDocs);

      setScanMessage("Discovering evidence files...");
      await discoverEvidence(defaultEvidence);
      if (current !== setupId) return;

      // Skip processed DB and case documents discovery in Acquire edition
      if (!isAcquireEdition()) {
        setScanMessage("Discovering processed databases...");
        await discoverDatabases(defaultProcessed);
        if (current !== setupId) return;

        setScanMessage("Looking for case documents...");
        await discoverCaseDocuments(defaultCaseDocs);
        if (current !== setupId) return;
      }

      log.debug(" Auto-discovery complete, moving to step 1");
      setStep(1);
    } catch (err) {
      if (current !== setupId) return;
      log.error("Auto-discovery error:", err);
      setEvidencePath(projectRoot);
      setError(String(err));
      setProcessedDbPath(projectRoot);
      setCaseDocumentsPath(projectRoot);
      setStep(1);
    } finally {
      if (current === setupId) setScanning(false);
    }
  };

  // ── Folder template ─────────────────────────────────────────────────────

  const applyFolderTemplate = async (
    rootPath: string,
  ): Promise<Record<string, string> | null> => {
    if (!isTauri) {
      setError(BROWSER_DISCOVERY_MESSAGE);
      return null;
    }

    try {
      const template = isAcquireEdition() ? acquireFolderTemplate : caseFolderTemplate;
      const templateJson = JSON.stringify(template);
      const result = await invoke<{
        createdCount: number;
        existingCount: number;
        rolePaths: Record<string, string>;
        allPaths: string[];
      }>("create_folders_from_template", {
        templateJson: templateJson,
        rootPath: rootPath,
        caseName: null,
      });
      log.info(`Template applied: ${result.createdCount} created, ${result.existingCount} existing`);
      return result.rolePaths;
    } catch (err) {
      log.warn("Failed to apply folder template:", err);
      setError(`Failed to create folder structure: ${String(err)}`);
      return null;
    }
  };

  // ── Browse handlers ─────────────────────────────────────────────────────

  const canUseNativeFolderPicker = () => {
    if (isTauri) return true;
    if (props.onOpenProject) {
      props.onClose();
      props.onOpenProject();
      return false;
    }
    setError(BROWSER_FOLDER_PICKER_MESSAGE);
    return false;
  };

  const useProjectRoot = async (selected: string) => {
    if (!isTauri) return;
    const current = ++setupId;
    setError(null);
    if (!absoluteFolder(selected)) {
      setError("Enter the full path to an existing working folder.");
      return;
    }
    try {
      const directory = await invoke<boolean>("path_is_directory", { path: selected });
      if (current !== setupId) return;
      if (!directory) {
        setError("The working folder is unavailable. Choose an existing directory.");
        return;
      }
      const previousRoot = effectiveProjectRoot();
      const folderName = (path: string) => getBasename(path.replace(/[\\/]+$/, ""));
      if (!projectName() || projectName() === folderName(previousRoot)) setProjectName(folderName(selected));
      if (previousRoot !== selected) setExportsPath("");
      setLocalProjectRoot(selected);
      setDiscoveryStarted(true);
      await startAutoDiscovery(selected);
    } catch (err) {
      if (current === setupId) setError(String(err));
    }
  };

  const browseProjectRoot = async () => {
    if (!canUseNativeFolderPicker()) return;
    const current = ++setupId;
    try {
      const selected = await open({
        title: "Select Project Folder",
        directory: true,
        multiple: false,
      });
      if (selected && current === setupId) await useProjectRoot(selected);
    } catch (err) {
      if (current === setupId) setError(String(err));
    }
  };

  const browseAndCreateTemplate = async (name: string, examiner: string) => {
    if (!canUseNativeFolderPicker()) return;
    const current = ++setupId;
    try {
      const selected = await open({
        title: "Select Location for Case Folders",
        directory: true,
        multiple: false,
      });
      if (!selected || current !== setupId) return;

      try {
        const check = await checkPathWritable(selected);
        if (current !== setupId) return;
        if (!check.writable) {
          setError(check.reason);
          return;
        }
      } catch (err) {
        if (current !== setupId) return;
        log.warn("Writability check failed, attempting anyway:", err);
      }

      setProjectName(name);
      if (examiner) setOwnerName(examiner);

      const projectRoot = joinPath(selected, name);
      log.info(`Creating case folder structure at: ${projectRoot}`);
      setLocalProjectRoot(projectRoot);

      setScanMessage("Creating case folder structure...");
      setStep(0);
      setScanning(true);
      const rolePaths = await applyFolderTemplate(projectRoot);
      if (current !== setupId) return;
      if (!rolePaths) {
        log.warn("Template folder creation failed, aborting wizard flow");
        setScanning(false);
        setStep(-1);
        return;
      }

      if (rolePaths.evidence) setEvidencePath(rolePaths.evidence);
      if (rolePaths.processedDb) setProcessedDbPath(rolePaths.processedDb);
      if (rolePaths.caseDocuments) setCaseDocumentsPath(rolePaths.caseDocuments);
      if (rolePaths.exports) setExportsPath(rolePaths.exports);

      setDiscoveryStarted(true);
      startAutoDiscovery(projectRoot);
    } catch (err) {
      if (current !== setupId) return;
      log.error("browseAndCreateTemplate error:", err);
      setError(String(err));
      setScanning(false);
      setStep(-1);
    }
  };

  const createBrowserPreviewProject = () => {
    if (isTauri) return;

    const root = "browser-preview-project";
    setLocalProjectRoot(root);
    setProjectName("Browser Preview Project");
    setEvidencePath(`${root}/Evidence`);
    setProcessedDbPath(`${root}/Processed`);
    setCaseDocumentsPath(`${root}/Case.Documents`);
    setExportsPath(`${root}/Exports`);
    setDiscoveredEvidence([]);
    setDiscoveredDatabases([]);
    setSuggestedEvidence([]);
    setSuggestedProcessed([]);
    setSuggestedCaseDocs([]);
    setDiscoveredCaseDocCount(0);
    setLoadStoredHashes(false);
    setError(null);

    props.onComplete({
      projectName: "Browser Preview Project",
      projectRoot: root,
      evidencePath: `${root}/Evidence`,
      processedDbPath: `${root}/Processed`,
      caseDocumentsPath: `${root}/Case.Documents`,
      exportsPath: `${root}/Exports`,
      discoveredEvidence: [],
      discoveredDatabases: [],
      loadStoredHashes: false,
    });
  };

  const browseEvidence = async () => {
    if (!canUseNativeFolderPicker()) return;
    const request = evidenceId;
    try {
      const selected = await open({
        title: "Select Evidence Directory",
        directory: true,
        multiple: false,
        defaultPath: effectiveProjectRoot(),
      });
      if (selected && request === evidenceId) await discoverEvidence(selected);
    } catch (err) {
      if (request === evidenceId) setError(String(err));
    }
  };

  const browseProcessed = async () => {
    if (!canUseNativeFolderPicker()) return;
    const request = databaseId;
    try {
      const selected = await open({
        title: "Select Processed Database Directory",
        directory: true,
        multiple: false,
        defaultPath: effectiveProjectRoot(),
      });
      if (selected && request === databaseId) await discoverDatabases(selected);
    } catch (err) {
      if (request === databaseId) setError(String(err));
    }
  };

  const browseCaseDocs = async () => {
    if (!canUseNativeFolderPicker()) return;
    const request = documentsId;
    try {
      const selected = await open({
        title: "Select Case Documents Directory",
        directory: true,
        multiple: false,
        defaultPath: effectiveProjectRoot(),
      });
      if (selected && request === documentsId) await discoverCaseDocuments(selected);
    } catch (err) {
      if (request === documentsId) setError(String(err));
    }
  };

  // ── Hash loading ────────────────────────────────────────────────────────

  const loadHashesForEvidence = async () => {
    const files = discoveredEvidence();
    if (files.length === 0) {
      finalizeSetup();
      return;
    }

    if (!isTauri) {
      setError(BROWSER_DISCOVERY_MESSAGE);
      setLoadedStoredHashes(new Map());
      finalizeSetup();
      return;
    }

    setHashLoadingProgress({ current: 0, total: files.length, currentFile: "", hashCount: 0 });
    const hashMap = new Map<string, StoredHash[]>();
    activeHashLoad = hashMap;
    let totalHashCount = 0;

    for (let i = 0; i < files.length; i++) {
      const filePath = files[i];
      const filename = getBasename(filePath) || filePath;
      setHashLoadingProgress({
        current: i + 1,
        total: files.length,
        currentFile: filename,
        hashCount: totalHashCount,
      });

      try {
        const hashes = await invoke<StoredHash[]>("get_stored_hashes_only", {
          inputPath: filePath,
        });
        if (activeHashLoad !== hashMap) return;
        if (hashes && hashes.length > 0) {
          hashMap.set(filePath, hashes);
          totalHashCount += hashes.length;
          setHashLoadingProgress((prev) => ({ ...prev, hashCount: totalHashCount }));
        }
      } catch (err) {
        if (activeHashLoad !== hashMap) return;
        log.warn(`Failed to load hashes for ${filename}:`, err);
      }
    }

    activeHashLoad = undefined;
    setLoadedStoredHashes(hashMap);
    finalizeSetup();
  };

  // ── Finalize ────────────────────────────────────────────────────────────

  const finalizeSetup = (skipEvidenceScan = false) => {
    const root = effectiveProjectRoot();
    const locations: ProjectLocations = {
      projectName: projectName() || getBasename(root),
      ownerName: ownerName() || undefined,
      caseNumber: caseNumber() || undefined,
      caseName: caseName() || undefined,
      projectRoot: root,
      evidencePath: evidencePath(),
      processedDbPath: processedDbPath(),
      caseDocumentsPath: caseDocumentsPath(),
      exportsPath: exportsPath(),
      skipEvidenceScan,
      preserveLocations: true,
      discoveredEvidence: skipEvidenceScan ? [] : discoveredEvidence(),
      discoveredDatabases: discoveredDatabases(),
      loadStoredHashes: loadStoredHashes(),
      loadedStoredHashes: !skipEvidenceScan && loadStoredHashes() ? loadedStoredHashes() : undefined,
    };
    props.onComplete(locations);
  };

  const handleContinue = () => {
    if (scanning() || activeHashLoad) return;
    // Review the new count before approving the paths for project creation.
    if (needsEvidenceScan()) {
      void discoverEvidence(evidencePath());
      return;
    }
    if (isTauri && !evidenceCount() && !props.pendingPaths?.length) {
      setError("No evidence found. Select a different folder or choose Create without evidence.");
      return;
    }
    if (showHashLoadingStep()) {
      setStep(2);
      loadHashesForEvidence();
    } else {
      finalizeSetup();
    }
  };

  const cancelHashLoading = () => {
    if (!activeHashLoad) return;
    setLoadedStoredHashes(activeHashLoad);
    activeHashLoad = undefined;
    finalizeSetup();
  };

  const handleSkip = () => finalizeSetup(true);

  // ── Open/close effect ───────────────────────────────────────────────────

  createEffect(
    on(
      () => [props.isOpen, props.projectRoot] as const,
      ([isOpen, projectRoot]) => {
        if (isOpen && projectRoot && !discoveryStarted()) {
          log.debug(" Effect triggered - starting discovery with provided root");
          setDiscoveryStarted(true);
          setStep(0);
          if (!projectName()) {
            const folderName = getBasename(projectRoot);
            setProjectName(folderName);
          }
          startAutoDiscovery(projectRoot);
        } else if (isOpen && !projectRoot && !discoveryStarted()) {
          log.debug(" Effect triggered - no project root, showing folder selection");
          setStep(-1);
        } else if (!isOpen) {
          ++setupId;
          ++databaseId;
          ++documentsId;
          invalidateEvidence();
          setScanning(false);
          setDiscoveryStarted(false);
          setLocalProjectRoot("");
          setExportsPath("");
          setEvidencePath("");
          setCaseDocumentsPath("");
          setProcessedDbPath("");
          setProjectName("");
          setOwnerName("");
          setCaseNumber("");
          setCaseName("");
          setStep(0);
          setDiscoveredDatabases([]);
          setSuggestedEvidence([]);
          setSuggestedProcessed([]);
          setSuggestedCaseDocs([]);
          setDiscoveredCaseDocCount(0);
          setLoadStoredHashes(true);
          setError(null);
        }
      },
    ),
  );

  return {
    step,
    setStep,
    useRecommendedFolders: () => startAutoDiscovery(effectiveProjectRoot()),
    projectName,
    setProjectName,
    ownerName,
    setOwnerName,
    caseNumber,
    setCaseNumber,
    caseName,
    setCaseName,
    effectiveProjectRoot,
    evidencePath,
    setEvidencePath,
    needsEvidenceScan,
    processedDbPath,
    setProcessedDbPath,
    caseDocumentsPath,
    setCaseDocumentsPath,
    exportsPath,
    setExportsPath,
    loadStoredHashes,
    setLoadStoredHashes,
    discoveredEvidence,
    discoveredDatabases,
    discoveredCaseDocCount,
    discoverCaseDocuments,
    scanning,
    scanMessage,
    error,
    setError,
    suggestedEvidence,
    suggestedProcessed,
    suggestedCaseDocs,
    evidenceChips,
    processedChips,
    caseDocsChips,
    showHashLoadingStep,
    hashProgressPercent,
    evidenceCount,
    databaseCount,
    hashLoadingProgress,
    loadedStoredHashes,
    browseProjectRoot,
    useProjectRoot,
    browseAndCreateTemplate,
    createBrowserPreviewProject,
    browseEvidence,
    browseProcessed,
    browseCaseDocs,
    discoverEvidence,
    discoverDatabases,
    handleContinue,
    handleSkip,
    cancelHashLoading,
  };
}
