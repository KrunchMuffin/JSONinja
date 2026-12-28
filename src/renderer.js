// Largest document the editor's textarea stays responsive with
const EDITOR_MAX_LINES = 20000;
const EDITOR_MAX_CHARS = 2000000;
// Lines shown on each side of the problem for documents too big to edit
const EXCERPT_CONTEXT = 100;
const MAX_LINE_DISPLAY = 2000;

function countLines(text) {
    let count = 1;
    for (let i = text.indexOf('\n'); i !== -1; i = text.indexOf('\n', i + 1)) count++;
    return count;
}

// Lines first..last (1-based, inclusive) without splitting the whole text
function sliceLines(text, first, last) {
    let pos = 0;
    for (let line = 1; line < first; line++) {
        pos = text.indexOf('\n', pos) + 1;
        if (pos === 0) return [];
    }
    const out = [];
    for (let line = first; line <= last; line++) {
        const end = text.indexOf('\n', pos);
        out.push((end === -1 ? text.slice(pos) : text.slice(pos, end)).replace(/\r$/, ''));
        if (end === -1) break;
        pos = end + 1;
    }
    return out;
}

// Keeps huge single lines displayable by showing a window around a column
function clipLine(line, column) {
    if (line.length <= MAX_LINE_DISPLAY) return line;
    const start = Math.max(0, Math.min(column - 1 - MAX_LINE_DISPLAY / 2, line.length - MAX_LINE_DISPLAY));
    const end = start + MAX_LINE_DISPLAY;
    return (start > 0 ? '\u2026' : '') + line.slice(start, end) + (end < line.length ? '\u2026' : '');
}

class JSONViewer {
    constructor() {
        this.tabs = [];
        this.activeTabId = null;
        this.tabCounter = 0;
        this.searchResults = [];
        this.currentSearchIndex = -1;
        this.settings = this.getDefaultSettings();

        this.init();
    }

    getDefaultSettings() {
        return {
            theme: 'dark',
            fontFamily: "'Fira Code', 'Consolas', monospace",
            fontSize: 14,
            colors: {
                key: '#9cdcfe',
                string: '#ce9178',
                number: '#b5cea8',
                boolean: '#569cd6',
                null: '#808080',
                bracket: '#d4d4d4',
                object: '#ffd700',
                array: '#ff6b6b'
            },
            behavior: {
                autoExpand: false,
                showDataTypes: true,
                highlightMatches: true,
                showLineNumbers: true,
                rainbowBrackets: false,
                showStringLength: false,  // Show character count for long strings
                showArrayIndices: true,   // Show [0], [1] indices for array items
                stringLengthThreshold: 20, // Character threshold for showing length badges
                indentSize: 2,  // Number of spaces for JSON indentation
                showWhitespace: false,  // Show whitespace characters like spaces and tabs
                showStatsBar: true,  // Show the document's size and counts below the viewer
                showPathDisplay: true  // Show the path of the clicked line below the viewer
            }
        };
    }

    async init() {
        await this.loadSettings();
        this.applySettings();
        this.bindEvents();
        this.bindNativeEvents();
        this.updateUI();
        await this.loadAppVersion();
    }

    async loadAppVersion() {
        if (window.nativeAPI && window.nativeAPI.getVersion) {
            try {
                const version = await window.nativeAPI.getVersion();
                const versionElement = document.getElementById('appVersion');
                if (versionElement) {
                    versionElement.textContent = version;
                }
            } catch (error) {
                console.error('Failed to load app version:', error);
            }
        }
    }

    bindEvents() {
        // Tab management
        document.getElementById('newTabBtn').addEventListener('click', () => this.createNewTab());

        // File operations
        document.getElementById('loadFileBtn').addEventListener('click', () => this.showFileDialog());
        document.getElementById('pasteJsonBtn').addEventListener('click', () => this.showPasteModal());
        document.getElementById('welcomeLoadBtn').addEventListener('click', () => this.showFileDialog());
        document.getElementById('welcomePasteBtn').addEventListener('click', () => this.showPasteModal());

        // Gutter toggles are re-rendered constantly, so delegate instead of binding each one
        document.addEventListener('click', (e) => {
            const toggle = e.target.closest('.gutter-toggle');
            if (toggle) {
                this.toggleRegion(parseInt(toggle.dataset.line, 10));
            }
        });
        document.getElementById('validateBtn').addEventListener('click', () => this.validateCurrentTab());
        document.getElementById('formatBtn').addEventListener('click', () => this.formatCurrentTab());
        document.getElementById('minifyBtn').addEventListener('click', () => this.minifyCurrentTab());
        document.getElementById('editBtn').addEventListener('click', () => this.editCurrentTab());

        // View controls
        document.getElementById('expandAllBtn').addEventListener('click', () => this.expandAll());
        document.getElementById('collapseAllBtn').addEventListener('click', () => this.collapseAll());
        document.getElementById('fullscreenBtn').addEventListener('click', () => this.toggleFullscreen());
        document.getElementById('showLineNumbers').addEventListener('change', (e) => {
            this.settings.behavior.showLineNumbers = e.target.checked;
            // Just toggle the body class - no re-render needed!
            document.body.classList.toggle('show-line-numbers', e.target.checked);
            
            // Also update the viewer classes
            const viewer = document.querySelector('.json-viewer');
            if (viewer) {
                viewer.classList.toggle('with-line-numbers', e.target.checked);
                
                // Check if we have collapsible regions
                const hasCollapsible = this.collapsibleRegions && Object.keys(this.collapsibleRegions).length > 0;
                viewer.classList.toggle('has-collapsible-regions', hasCollapsible);
            }
        });

        // Quick settings
        document.getElementById('settingsBtn').addEventListener('click', () => this.showSettings());
        document.getElementById('fontSizeRange').addEventListener('input', (e) => {
            const size = parseInt(e.target.value);
            this.settings.fontSize = size;
            document.getElementById('fontSizeValue').textContent = size + 'px';
            this.applyFontSettings();
        });

        // Search functionality with debouncing
        let searchTimeout;
        const searchInput = document.getElementById('searchInput');
        
        const searchKeys = document.getElementById('searchKeys');
        const searchSoon = () => {
            clearTimeout(searchTimeout);
            searchTimeout = setTimeout(() => this.performSearch(), 300);
        };
        searchInput.addEventListener('input', searchSoon);
        searchKeys.addEventListener('input', searchSoon);

        // Add Enter key support for search navigation, from either box
        const navigateOnEnter = (e) => {
            if (e.key === 'Enter') {
                e.preventDefault(); // Prevent form submission if in a form
                
                if (this.searchResults && this.searchResults.length > 0) {
                    if (e.shiftKey) {
                        // Shift+Enter goes to previous result
                        this.previousSearchResult();
                    } else {
                        // Enter goes to next result
                        this.nextSearchResult();
                    }
                }
            }
        };
        searchInput.addEventListener('keydown', navigateOnEnter);
        searchKeys.addEventListener('keydown', navigateOnEnter);
        document.getElementById('searchPrev').addEventListener('click', () => this.previousSearchResult());
        document.getElementById('searchNext').addEventListener('click', () => this.nextSearchResult());
        document.getElementById('closeSearch').addEventListener('click', () => this.hideSearch());
        document.querySelectorAll('input[name="searchType"]').forEach(radio => {
            radio.addEventListener('change', () => {
                // Limiting by key only applies when searching values
                searchKeys.hidden = radio.value !== 'value';
                this.performSearch();
            });
        });

        // Settings panel
        document.getElementById('closeSettings').addEventListener('click', () => this.hideSettings());
        document.getElementById('saveSettings').addEventListener('click', () => this.saveSettings());
        document.getElementById('resetSettings').addEventListener('click', () => this.resetSettings());

        // Settings controls
        document.getElementById('themeSelect').addEventListener('change', (e) => {
            this.settings.theme = e.target.value;
            this.applyTheme();
        });

        document.getElementById('fontFamilySelect').addEventListener('change', (e) => {
            this.settings.fontFamily = e.target.value;
            this.applyFontSettings();
        });

        document.getElementById('settingsFontSize').addEventListener('input', (e) => {
            const size = parseInt(e.target.value);
            this.settings.fontSize = size;
            document.getElementById('settingsFontSizeValue').textContent = size + 'px';
            this.applyFontSettings();
        });

        // Color settings
        Object.keys(this.settings.colors).forEach(colorType => {
            const colorInput = document.getElementById(colorType + 'Color');
            if (colorInput) {
                colorInput.addEventListener('change', (e) => {
                    this.settings.colors[colorType] = e.target.value;
                    this.applyColorSettings();
                    this.updateActiveTabView(); // Refresh the view to show new colors
                });
            }
        });

        // Behavior settings
        document.getElementById('autoExpand').addEventListener('change', (e) => {
            this.settings.behavior.autoExpand = e.target.checked;
        });
        document.getElementById('showDataTypes').addEventListener('change', (e) => {
            this.settings.behavior.showDataTypes = e.target.checked;
            this.updateActiveTabView();
        });
        document.getElementById('highlightMatches').addEventListener('change', (e) => {
            this.settings.behavior.highlightMatches = e.target.checked;
        });

        // Rainbow Brackets (settings panel)
        const settingsRainbowBrackets = document.querySelector('.settings-panel #rainbowBrackets');
        if (settingsRainbowBrackets) {
            settingsRainbowBrackets.addEventListener('change', (e) => {
                this.settings.behavior.rainbowBrackets = e.target.checked;
                this.updateActiveTabViewPreservingState();
                this.updateSettingsUI(); // Sync with sidebar
            });
        }

        // JSON input modal
        document.getElementById('closeJsonModal').addEventListener('click', () => this.hidePasteModal());
        document.getElementById('cancelJsonInput').addEventListener('click', () => this.hidePasteModal());
        document.getElementById('loadJsonInput').addEventListener('click', () => this.loadJsonFromInput());

        // Keyboard shortcuts
        document.addEventListener('keydown', (e) => this.handleKeyboardShortcuts(e));

        // Rainbow Brackets (sidebar)
        document.getElementById('rainbowBrackets').addEventListener('change', (e) => {
            this.settings.behavior.rainbowBrackets = e.target.checked;
            this.updateActiveTabViewPreservingState();
            this.updateSettingsUI(); // Sync with settings panel
        });
        
        // Show Whitespace (sidebar)
        document.getElementById('showWhitespace').addEventListener('change', (e) => {
            this.settings.behavior.showWhitespace = e.target.checked;
            // Toggle the body class AND re-render to add/remove whitespace spans
            document.body.classList.toggle('show-whitespace', e.target.checked);
            this.updateActiveTabViewPreservingState(); // Re-render to show/hide whitespace
            this.updateSettingsUI(); // Sync with settings panel
        });

        // Stats Bar and Path Display (sidebar)
        document.getElementById('showStatsBar').addEventListener('change', (e) => {
            this.settings.behavior.showStatsBar = e.target.checked;
            this.updateStatusBar();
        });
        document.getElementById('showPathDisplay').addEventListener('change', (e) => {
            this.settings.behavior.showPathDisplay = e.target.checked;
            this.updateStatusBar();
            this.markSelectedLine();
        });

        // Clicking a line shows its path; dragging to select text doesn't
        document.getElementById('tabContent').addEventListener('click', (e) => {
            const line = e.target.closest('.json-line');
            const tab = this.getActiveTab();
            if (!line || !this.hasDocument(tab)) return;
            const selection = window.getSelection();
            if (selection && !selection.isCollapsed) return;
            this.selectLine(tab, parseInt(line.getAttribute('data-line'), 10));
        });
        document.getElementById('statusBarPath').addEventListener('click', () => this.copySelectedPath());

        // Array Indices (settings panel)
        document.getElementById('showArrayIndices').addEventListener('change', (e) => {
            this.settings.behavior.showArrayIndices = e.target.checked;
            this.updateActiveTabViewPreservingState();
            this.updateSettingsUI(); // Sync with sidebar
        });

        // String Length (settings panel)
        document.getElementById('showStringLength').addEventListener('change', (e) => {
            this.settings.behavior.showStringLength = e.target.checked;
            this.updateActiveTabViewPreservingState();
            this.updateSettingsUI(); // Sync with sidebar
        });

        // String Length Threshold (settings panel)
        document.getElementById('stringLengthThreshold').addEventListener('input', (e) => {
            const threshold = parseInt(e.target.value);
            this.settings.behavior.stringLengthThreshold = threshold;
            document.getElementById('stringLengthThresholdValue').textContent = threshold + ' chars';
            if (this.settings.behavior.showStringLength) {
                this.updateActiveTabViewPreservingState();
            }
        });
    }

    bindNativeEvents() {
        if (window.nativeAPI) {
            // Before onFileOpened, which tells the backend the page is ready and starts the update check
            this.bindUpdateBanner();
            this.bindMoreApps();

            window.nativeAPI.onFileOpened((event, data) => {
                
                // Create new tab and get its ID
                const newTabId = this.createNewTab();
                
                // Find the newly created tab
                const activeTab = this.tabs.find(tab => tab.id === newTabId);
                if (activeTab) {
                    // Store file metadata BEFORE loading content
                    activeTab.filePath = data.filePath;
                    activeTab.encoding = data.encoding || 'utf-8';
                    activeTab.hasEncodingIssues = data.hasEncodingIssues || false;
                    activeTab.wasAutoDetected = data.wasAutoDetected || false;
                }
                
                // Load the content - this will trigger updateContentUI which will show the warning if needed
                if (activeTab) this.loadJsonContent(data.content, data.fileName, activeTab);
                
            });

            window.nativeAPI.onCloseRequested(() => this.confirmQuit());
            window.nativeAPI.onSave(() => this.saveTab(this.getActiveTab()));
            window.nativeAPI.onNewTab(() => this.createNewTab());
            window.nativeAPI.onCloseTab(() => this.closeCurrentTab());
            window.nativeAPI.onToggleSettings(() => this.toggleSettings());
            window.nativeAPI.onToggleSearch(() => this.toggleSearch());
            window.nativeAPI.onExpandAll(() => this.expandAll());
            window.nativeAPI.onCollapseAll(() => this.collapseAll());
        }
    }

    bindUpdateBanner() {
        const banner = document.getElementById('updateBanner');
        const text = document.getElementById('updateText');
        const installBtn = document.getElementById('updateInstallBtn');
        let update = null;

        window.nativeAPI.onUpdateAvailable((event, info) => {
            update = info;
            text.textContent = `JSONinja ${info.version} is available.`;
            // The portable exe and Linux deb/rpm can't replace themselves
            installBtn.textContent = info.canInstall ? 'Install and Restart' : 'Download';
            installBtn.disabled = false;
            banner.hidden = false;
        });

        window.nativeAPI.onUpdateProgress((event, { downloaded, total }) => {
            const percent = total ? ` ${Math.round((downloaded / total) * 100)}%` : '';
            text.textContent = `Downloading JSONinja ${update.version}...${percent}`;
        });

        installBtn.addEventListener('click', async () => {
            if (!update.canInstall) {
                window.nativeAPI.openReleasesPage();
                return;
            }
            installBtn.disabled = true;
            text.textContent = `Downloading JSONinja ${update.version}...`;
            let result = await window.nativeAPI.downloadUpdate();
            // Installing closes JSONinja, so unsaved changes come first,
            // including anything edited during the download
            if (result.success && !(await this.settleUnsaved())) {
                text.textContent = `JSONinja ${update.version} is ready to install.`;
                installBtn.disabled = false;
                return;
            }
            if (result.success) result = await window.nativeAPI.installUpdate();
            if (!result.success) {
                text.textContent = `Update failed: ${result.error}`;
                installBtn.disabled = false;
            }
        });

        document.getElementById('updateNotesBtn').addEventListener('click', () => window.nativeAPI.openReleasesPage());
        document.getElementById('updateDismissBtn').addEventListener('click', () => {
            banner.hidden = true;
            window.nativeAPI.dismissUpdate(update.version);
        });
    }

    handleKeyboardShortcuts(e) {
        // F11 for fullscreen (without ctrl/cmd)
        if (e.key === 'F11') {
            e.preventDefault();
            this.toggleFullscreen();
            return;
        }

        if (e.ctrlKey || e.metaKey) {
            switch (e.key) {
                // Native menu accelerators don't fire while WebView2 has focus,
                // so Windows relies on the page handling these shortcuts
                case 'o':
                    e.preventDefault();
                    this.showFileDialog();
                    break;
                case 's':
                    e.preventDefault();
                    this.saveTab(this.getActiveTab());
                    break;
                case 't':
                    e.preventDefault();
                    this.createNewTab();
                    break;
                case 'w':
                    e.preventDefault();
                    this.closeCurrentTab();
                    break;
                case 'f':
                    e.preventDefault();
                    this.toggleSearch();
                    break;
                case ',':
                    e.preventDefault();
                    this.toggleSettings();
                    break;
                case 'e':
                    e.preventDefault();
                    if (e.shiftKey) {
                        this.collapseAll();
                    } else {
                        this.expandAll();
                    }
                    break;
            }
        }

        if (e.key === 'Escape') {
            this.hideSearch();
            this.hideSettings();
            this.hidePasteModal();
        }
    }

    createNewTab() {
        const tabId = `tab-${++this.tabCounter}`;
        const tab = {
            id: tabId,
            title: 'Untitled',
            baseTitle: 'Untitled',
            content: null,
            editing: false,
            dirty: false,
            lineEnding: '\n',
            jsonData: null,
            loaded: false,
            isValid: null,
            filePath: null,
            encoding: 'utf-8',
            hasEncodingIssues: false
        };

        this.tabs.push(tab);
        this.activeTabId = tabId;
        this.updateTabsUI();
        this.updateContentUI();
        this.hideWelcome();
        return tabId; // Return the tab ID
    }

    // confirm() is asynchronous in the app (see native-bridge.js), so every
    // question is awaited
    async closeTab(tabId) {
        const closing = this.tabs.find(tab => tab.id === tabId);
        if (!closing) return;
        if (closing.dirty && !(await confirm(`"${closing.baseTitle}" has unsaved changes. Close it anyway?`))) return;

        // Tabs may have changed while the question was open
        const index = this.tabs.indexOf(closing);
        if (index === -1) return;
        this.tabs.splice(index, 1);

        if (this.activeTabId === tabId) {
            if (this.tabs.length > 0) {
                const newActiveIndex = Math.min(index, this.tabs.length - 1);
                this.activeTabId = this.tabs[newActiveIndex].id;
            } else {
                this.activeTabId = null;
                this.showWelcome();
            }
        }

        this.updateTabsUI();
        this.updateContentUI();
    }

    closeCurrentTab() {
        if (this.activeTabId) {
            this.closeTab(this.activeTabId);
        }
    }

    switchToTab(tabId) {
        this.activeTabId = tabId;
        this.updateTabsUI();
        this.updateContentUI();
    }

    updateTabsUI() {
        const tabsContainer = document.getElementById('tabs');
        tabsContainer.innerHTML = '';

        this.tabs.forEach(tab => {
            const tabElement = document.createElement('div');
            tabElement.className = `tab ${tab.id === this.activeTabId ? 'active' : ''}`;
            // Titles come from file names, so never build them as HTML
            const titleSpan = document.createElement('span');
            titleSpan.className = 'tab-title';
            titleSpan.title = tab.title;
            titleSpan.textContent = tab.title;

            const closeBtn = document.createElement('button');
            closeBtn.className = 'tab-close';
            closeBtn.textContent = '×';
            closeBtn.addEventListener('click', () => this.closeTab(tab.id));

            tabElement.append(titleSpan, closeBtn);
            tabElement.addEventListener('click', (e) => {
                if (!e.target.classList.contains('tab-close')) {
                    this.switchToTab(tab.id);
                }
            });
            tabsContainer.appendChild(tabElement);
        });

        // Every change to a tab's saved state ends up here. The backend uses
        // this to decide whether closing the window needs to ask first.
        const unsaved = this.tabs.some(tab => tab.dirty);
        if (unsaved !== this.reportedUnsaved && window.nativeAPI && window.nativeAPI.setUnsaved) {
            this.reportedUnsaved = unsaved;
            window.nativeAPI.setUnsaved(unsaved);
        }
    }

    // Update the updateContentUI method to include word wrap class
    updateContentUI() {
        this.virtualView = null;
        this.updateStatusBar();

        const tabContent = document.getElementById('tabContent');
        tabContent.innerHTML = '';

        if (!this.activeTabId) return;

        const activeTab = this.tabs.find(tab => tab.id === this.activeTabId);
        if (!activeTab) return;

        const contentDiv = document.createElement('div');
        contentDiv.className = 'tab-content active';

        // Show encoding warning if needed (before JSON content)
        // Show warning for encoding issues OR auto-detected encoding
        if ((activeTab.hasEncodingIssues || activeTab.wasAutoDetected) && activeTab.filePath && activeTab.encoding) {
            const warningDiv = activeTab.wasAutoDetected ? 
                this.createEncodingSuccess(activeTab.encoding) : 
                this.createEncodingWarning(activeTab.encoding);
            if (warningDiv) {
                contentDiv.appendChild(warningDiv);
            }
        }

        if (!activeTab.editing && activeTab.isValid && activeTab.format && activeTab.format !== 'json') {
            contentDiv.appendChild(this.createFormatBanner(activeTab));
        }

        if (activeTab.editing) {
            this.renderEditor(activeTab, contentDiv);
        } else if (this.hasDocument(activeTab)) {
            // Check file size and use appropriate rendering method
            const jsonText = JSON.stringify(activeTab.jsonData, null, this.settings.behavior.indentSize || 2);
            const lineCount = jsonText.split('\n').length;
            const isLargeFile = lineCount > 5000; // Threshold for progressive rendering
            const isVeryLargeFile = lineCount > 50000; // Threshold for virtual scrolling

            if (isVeryLargeFile) {
                this.renderVirtualJSON(activeTab, contentDiv, jsonText);
            } else if (isLargeFile) {
                this.renderLargeJSON(activeTab, contentDiv, jsonText);
            } else {
                this.renderNormalJSON(activeTab, contentDiv);
            }
        }

        tabContent.appendChild(contentDiv);
        this.markSelectedLine();
    }

    renderNormalJSON(activeTab, contentDiv) {
        const viewer = document.createElement('div');
        viewer.className = `json-viewer ${this.settings.behavior.showLineNumbers ? 'with-line-numbers' : ''}`;

        const jsonContent = document.createElement('div');
        jsonContent.className = 'json-content';
        jsonContent.innerHTML = this.renderJSON(activeTab.jsonData, 0, true, '');
        viewer.appendChild(jsonContent);

        // Always render line numbers, CSS will control visibility
        const hasCollapsibleRegions = this.collapsibleRegions && Object.keys(this.collapsibleRegions).length > 0;
        const lineNumbers = this.generateLineNumbers(activeTab.jsonData, false);
        const lineNumbersDiv = document.createElement('div');
        lineNumbersDiv.className = 'line-numbers';
        lineNumbersDiv.innerHTML = lineNumbers;
        viewer.appendChild(lineNumbersDiv);
        
        // Set initial viewer classes
        viewer.classList.toggle('with-line-numbers', this.settings.behavior.showLineNumbers);
        viewer.classList.toggle('has-collapsible-regions', hasCollapsibleRegions);

        // Status indicator
        const statusDiv = document.createElement('div');
        statusDiv.className = `status-indicator ${activeTab.isValid ? 'status-valid' : 'status-invalid'}`;
        statusDiv.textContent = activeTab.isValid ? 'Valid JSON' : 'Invalid JSON';
        viewer.appendChild(statusDiv);

        contentDiv.appendChild(viewer);
    }


    renderLargeJSON(activeTab, contentDiv, jsonText) {
        // Show loading indicator
        const loadingDiv = document.createElement('div');
        loadingDiv.className = 'loading-indicator';
        loadingDiv.innerHTML = '<div class="spinner"></div><p>Processing large file...</p>';
        contentDiv.appendChild(loadingDiv);

        // Use requestIdleCallback for progressive rendering
        const renderCallback = () => {
            const viewer = document.createElement('div');
            viewer.className = `json-viewer ${this.settings.behavior.showLineNumbers ? 'with-line-numbers' : ''}`;

            // Create containers
            const jsonContent = document.createElement('div');
            jsonContent.className = 'json-content';
            
            const lineNumbersDiv = document.createElement('div');
            lineNumbersDiv.className = 'line-numbers';

            // Process in chunks
            const lines = jsonText.split('\n');
            const CHUNK_SIZE = 1000;
            let currentIndex = 0;
            let hiddenLines = new Uint8Array(0);

            // Build collapsible regions and bracket levels once
            if (lines.length > 0) {
                this.prepareRegions(lines, activeTab);
                hiddenLines = this.hiddenLineFlags(lines.length);
                this.lineMeta = this.buildLineMeta(activeTab.jsonData, lines.length);
                if (this.settings.behavior.rainbowBrackets) {
                    this.bracketLevels = this.calculateBracketLevels(lines);
                }
            }

            const processChunk = () => {
                const fragment = document.createDocumentFragment();
                const lineNumberFragment = document.createDocumentFragment();
                
                const endIndex = Math.min(currentIndex + CHUNK_SIZE, lines.length);
                
                // Process lines in this chunk
                for (let i = currentIndex; i < endIndex; i++) {
                    const lineNumber = i + 1;
                    const line = lines[i];
                    
                    const isHidden = hiddenLines[lineNumber] === 1;
                    const isCollapsible = this.collapsibleRegions && this.collapsibleRegions[lineNumber];
                    const isCollapsed = isCollapsible && isCollapsible.collapsed;
                    const stateClasses = `${isHidden ? ' json-line-hidden' : ''}${isCollapsed ? ' collapsed-region' : ''}`;

                    // Create line element
                    const lineDiv = document.createElement('div');
                    lineDiv.className = `json-line${stateClasses}`;
                    lineDiv.setAttribute('data-line', lineNumber);
                    lineDiv.innerHTML = this.highlightJsonLine(line, lineNumber);
                    fragment.appendChild(lineDiv);

                    // Create line number element with toggle if needed
                    if (isCollapsible) {
                        const lineNumDiv = document.createElement('div');
                        lineNumDiv.className = `line-number-with-toggle${stateClasses}`;
                        lineNumDiv.setAttribute('data-line', lineNumber);
                        lineNumDiv.innerHTML = `
                            <button class="gutter-toggle" data-line="${lineNumber}">${isCollapsed ? '▶' : '▼'}</button>
                            <span class="line-num">${lineNumber}</span>
                        `;
                        lineNumberFragment.appendChild(lineNumDiv);
                    } else {
                        const lineNumDiv = document.createElement('div');
                        lineNumDiv.className = `line-number${stateClasses}`;
                        lineNumDiv.setAttribute('data-line', lineNumber);
                        lineNumDiv.innerHTML = `<span class="line-num">${lineNumber}</span>`;
                        lineNumberFragment.appendChild(lineNumDiv);
                    }
                }
                
                // Append chunks to DOM
                jsonContent.appendChild(fragment);
                lineNumbersDiv.appendChild(lineNumberFragment);
                
                currentIndex = endIndex;
                
                // Update progress
                const progress = Math.round((currentIndex / lines.length) * 100);
                loadingDiv.querySelector('p').textContent = `Processing large file... ${progress}%`;
                
                // Continue processing or finish
                if (currentIndex < lines.length) {
                    requestIdleCallback(processChunk);
                } else {
                    // Remove loading indicator and add viewer
                    contentDiv.removeChild(loadingDiv);
                    
                    viewer.appendChild(jsonContent);
                    viewer.appendChild(lineNumbersDiv);
                    
                    // Set viewer classes
                    const hasCollapsibleRegions = this.collapsibleRegions && Object.keys(this.collapsibleRegions).length > 0;
                    viewer.classList.toggle('with-line-numbers', this.settings.behavior.showLineNumbers);
                    viewer.classList.toggle('has-collapsible-regions', hasCollapsibleRegions);
                    
                    // Status indicator
                    const statusDiv = document.createElement('div');
                    statusDiv.className = `status-indicator ${activeTab.isValid ? 'status-valid' : 'status-invalid'}`;
                    statusDiv.textContent = activeTab.isValid ? 'Valid JSON' : 'Invalid JSON';
                    viewer.appendChild(statusDiv);

                    contentDiv.appendChild(viewer);
                    this.markSelectedLine();
                }
            };
            
            // Start processing
            processChunk();
        };

        // Use requestIdleCallback with fallback
        if (window.requestIdleCallback) {
            requestIdleCallback(renderCallback);
        } else {
            setTimeout(renderCallback, 0);
        }
    }

    renderVirtualJSON(activeTab, contentDiv, jsonText) {
        // Show loading indicator
        const loadingDiv = document.createElement('div');
        loadingDiv.className = 'loading-indicator';
        loadingDiv.innerHTML = '<div class="spinner"></div><p>Preparing virtual scrolling for very large file...</p>';
        contentDiv.appendChild(loadingDiv);

        setTimeout(() => {
            const lines = jsonText.split('\n');
            // Count and remove empty lines at the end
            let emptyLinesRemoved = 0;
            while (lines.length > 0 && lines[lines.length - 1].trim() === '') {
                lines.pop();
                emptyLinesRemoved++;
            }
            const totalLines = lines.length;
            const VISIBLE_LINES = 100; // Number of lines to render at once
            
            // Find last non-empty line
            let lastNonEmptyLine = totalLines;
            for (let i = totalLines - 1; i >= 0; i--) {
                if (lines[i].trim() !== '') {
                    lastNonEmptyLine = i + 1;
                    break;
                }
            }
            
            console.log(`Virtual scrolling: ${lastNonEmptyLine} actual content lines out of ${totalLines} total (removed ${emptyLinesRemoved} trailing empty lines)`);
            
            // Get actual computed line height from CSS
            const computedStyle = getComputedStyle(document.documentElement);
            const fontSize = parseFloat(computedStyle.getPropertyValue('--font-size')) || 14;
            const lineHeightRatio = parseFloat(computedStyle.getPropertyValue('--line-height')) || 1.4;
            const LINE_HEIGHT = Math.ceil(fontSize * lineHeightRatio);
            console.log(`Line height calculated: ${LINE_HEIGHT}px (font: ${fontSize}px, ratio: ${lineHeightRatio})`);
            
            // Build collapsible regions and bracket levels once
            this.prepareRegions(lines, activeTab);
            this.lineMeta = this.buildLineMeta(activeTab.jsonData, lines.length);
            if (this.settings.behavior.rainbowBrackets) {
                this.bracketLevels = this.calculateBracketLevels(lines);
            }

            // Create viewer with virtual scrolling
            const viewer = document.createElement('div');
            viewer.className = `json-viewer ${this.settings.behavior.showLineNumbers ? 'with-line-numbers' : ''} virtual-scroll`;
            viewer.style.position = 'relative';
            viewer.style.height = '100%';
            viewer.style.maxHeight = '100%'; // Don't exceed container
            viewer.style.overflow = 'auto';

            // Create viewport container with correct height
            const viewport = document.createElement('div');
            // Scrolling works in rows of lines that aren't inside a closed region
            let shownLines = this.shownLineNumbers(lastNonEmptyLine);
            const setViewportHeight = () => {
                viewport.style.height = `${shownLines.length * LINE_HEIGHT}px`;
            };
            setViewportHeight();
            viewport.style.position = 'relative';

            // Create content container that will hold visible lines
            const jsonContent = document.createElement('div');
            jsonContent.className = 'json-content';
            jsonContent.style.position = 'absolute';
            jsonContent.style.width = '100%';

            // Create line numbers container with overflow hidden
            const lineNumbersContainer = document.createElement('div');
            lineNumbersContainer.style.position = 'absolute';
            lineNumbersContainer.style.left = '0';
            lineNumbersContainer.style.top = '0';
            lineNumbersContainer.style.width = '85px';
            lineNumbersContainer.style.height = '100%';
            lineNumbersContainer.style.overflow = 'hidden';
            
            const lineNumbersDiv = document.createElement('div');
            lineNumbersDiv.className = 'line-numbers';
            lineNumbersDiv.style.position = 'absolute';
            lineNumbersDiv.style.width = '100%';

            let currentStartLine = 0;
            let renderTimeout;

            const renderVisibleLines = () => {
                clearTimeout(renderTimeout);
                renderTimeout = setTimeout(() => {
                    const scrollTop = viewer.scrollTop;
                    const viewportHeight = viewer.clientHeight;
                    
                    // Calculate visible range with some buffer
                    const startRow = Math.max(0, Math.floor(scrollTop / LINE_HEIGHT) - 10);
                    const visibleLines = Math.ceil(viewportHeight / LINE_HEIGHT) + 20; // Add buffer
                    const endRow = Math.min(startRow + visibleLines, shownLines.length);
                    
                    // Don't render beyond actual content
                    if (startRow >= shownLines.length) {
                        return;
                    }

                    // Clear current content
                    jsonContent.innerHTML = '';
                    lineNumbersDiv.innerHTML = '';

                    // Set position based on scroll
                    jsonContent.style.top = `${startRow * LINE_HEIGHT}px`;
                    lineNumbersDiv.style.top = `${startRow * LINE_HEIGHT}px`;

                    // Render visible lines
                    const fragment = document.createDocumentFragment();
                    const lineNumberFragment = document.createDocumentFragment();

                    for (let row = startRow; row < endRow; row++) {
                        const lineNumber = shownLines[row];
                        const line = lines[lineNumber - 1];
                        const isCollapsible = this.collapsibleRegions && this.collapsibleRegions[lineNumber];
                        const isCollapsed = isCollapsible && isCollapsible.collapsed;
                        const collapsedClass = isCollapsed ? ' collapsed-region' : '';

                        // Create line element
                        const lineDiv = document.createElement('div');
                        lineDiv.className = `json-line${collapsedClass}`;
                        lineDiv.setAttribute('data-line', lineNumber);
                        lineDiv.style.height = `${LINE_HEIGHT}px`;
                        lineDiv.style.lineHeight = `${LINE_HEIGHT}px`;
                        lineDiv.style.margin = '0';
                        lineDiv.style.padding = '0';
                        lineDiv.innerHTML = this.highlightJsonLine(line, lineNumber);
                        fragment.appendChild(lineDiv);

                        // Create line number element
                        if (isCollapsible) {
                            const lineNumDiv = document.createElement('div');
                            lineNumDiv.className = `line-number-with-toggle${collapsedClass}`;
                            lineNumDiv.setAttribute('data-line', lineNumber);
                            lineNumDiv.style.height = `${LINE_HEIGHT}px`;
                            lineNumDiv.innerHTML = `
                                <button class="gutter-toggle" data-line="${lineNumber}">${isCollapsed ? '▶' : '▼'}</button>
                                <span class="line-num">${lineNumber}</span>
                            `;
                            lineNumberFragment.appendChild(lineNumDiv);
                        } else {
                            const lineNumDiv = document.createElement('div');
                            lineNumDiv.className = 'line-number';
                            lineNumDiv.setAttribute('data-line', lineNumber);
                            lineNumDiv.style.height = `${LINE_HEIGHT}px`;
                            lineNumDiv.innerHTML = `<span class="line-num">${lineNumber}</span>`;
                            lineNumberFragment.appendChild(lineNumDiv);
                        }
                    }

                    jsonContent.appendChild(fragment);
                    lineNumbersDiv.appendChild(lineNumberFragment);
                    this.markSelectedLine();
                }, 10); // Small debounce
            };

            // Set up scroll listener
            viewer.addEventListener('scroll', renderVisibleLines);

            // Opening or closing a region changes which lines there are to scroll through
            if (this.getActiveTab() === activeTab) {
                this.virtualView = {
                    refresh: () => {
                        shownLines = this.shownLineNumbers(lastNonEmptyLine);
                        setViewportHeight();
                        renderVisibleLines();
                    },
                    rowOfLine: (lineNumber) => this.rowOfLine(shownLines, lineNumber)
                };
            }

            // Assemble the viewer
            lineNumbersContainer.appendChild(lineNumbersDiv);
            viewport.appendChild(jsonContent);
            viewport.appendChild(lineNumbersContainer);
            viewer.appendChild(viewport);

            // Remove loading and add viewer
            contentDiv.removeChild(loadingDiv);
            
            // Set viewer classes
            const hasCollapsibleRegions = this.collapsibleRegions && Object.keys(this.collapsibleRegions).length > 0;
            viewer.classList.toggle('with-line-numbers', this.settings.behavior.showLineNumbers);
            viewer.classList.toggle('has-collapsible-regions', hasCollapsibleRegions);
            
            // Status indicator
            const statusDiv = document.createElement('div');
            statusDiv.className = `status-indicator ${activeTab.isValid ? 'status-valid' : 'status-invalid'}`;
            statusDiv.textContent = `${activeTab.isValid ? 'Valid' : 'Invalid'} JSON (${lastNonEmptyLine.toLocaleString()} lines)`;
            viewer.appendChild(statusDiv);
            
            contentDiv.appendChild(viewer);

            // Initial render
            renderVisibleLines();
        }, 0);
    }

    renderJSON(data, level = 0, isRoot = true, path = '') {
        // Generate clean JSON text with proper indentation
        const indentSize = this.settings.behavior.indentSize || 2;
        const jsonText = JSON.stringify(data, null, indentSize);
        const lines = jsonText.split('\n');
        
        
        // Build map of collapsible regions (preserve existing state)
        this.prepareRegions(lines);
        this.lineMeta = this.buildLineMeta(data, lines.length);
        
        // Calculate bracket levels for rainbow brackets
        if (this.settings.behavior.rainbowBrackets) {
            this.bracketLevels = this.calculateBracketLevels(lines);
        }
        
        // Convert each line to HTML with syntax highlighting
        const htmlLines = lines.map((line, index) => {
            const lineNumber = index + 1;
            const highlighted = this.highlightJsonLine(line, lineNumber);
            
            // Check if this line should be hidden due to collapsed region
            let isHidden = false;
            for (const startLine in this.collapsibleRegions) {
                const region = this.collapsibleRegions[startLine];
                if (region.collapsed && lineNumber > parseInt(startLine) && lineNumber <= region.endLine) {
                    isHidden = true;
                    break;
                }
            }
            
            const hiddenClass = isHidden ? ' json-line-hidden' : '';
            
            // Check if this is a collapsed region start line
            let collapsedIndicator = '';
            if (this.collapsibleRegions && this.collapsibleRegions[lineNumber] && this.collapsibleRegions[lineNumber].collapsed) {
                collapsedIndicator = ' collapsed-region';
            }
            
            const result = `<div class="json-line${hiddenClass}${collapsedIndicator}" data-line="${lineNumber}">${highlighted}</div>`;
            if (lineNumber === 6) {
            }
            return result;
        });
        
        return htmlLines.join('');
    }

    calculateBracketLevels(lines) {
        const bracketLevels = {};
        let currentLevel = 0;
        const bracketStack = []; // Stack to track opening brackets and their colors
        let arrayElementIndices = []; // Track element index at each array level
        
        lines.forEach((line, index) => {
            const lineNumber = index + 1;
            const trimmedLine = line.trim();
            
            // Store bracket info for this line
            const brackets = [];
            
            // Check if this line starts a new array element (excluding the array opening line itself)
            if (arrayElementIndices.length > 0 && 
                (trimmedLine.startsWith('{') || trimmedLine.startsWith('[') || 
                 /^"/.test(trimmedLine) || /^\d+/.test(trimmedLine) ||
                 trimmedLine.startsWith('true') || trimmedLine.startsWith('false') || 
                 trimmedLine.startsWith('null'))) {
                
                // Look at previous line to see if it ended with a comma (new element) or was the array opening
                if (index > 0) {
                    const prevLine = lines[index - 1].trim();
                    if (prevLine.endsWith(',')) {
                        // Increment the element index for the current array
                        arrayElementIndices[arrayElementIndices.length - 1]++;
                    }
                }
            }
            
            // Process each character in the line
            for (let i = 0; i < line.length; i++) {
                const char = line[i];
                
                if (char === '{' || char === '[') {
                    // Calculate color level
                    let colorLevel = currentLevel;
                    
                    // If we're inside an array, add the current element index
                    if (arrayElementIndices.length > 0) {
                        const currentElementIndex = arrayElementIndices[arrayElementIndices.length - 1];
                        colorLevel = currentLevel + currentElementIndex;
                    }
                    
                    brackets.push({ char, level: colorLevel, position: i });
                    
                    // Push bracket info to stack for matching closing bracket
                    bracketStack.push({
                        char: char,
                        level: colorLevel,
                        depth: currentLevel,
                        isArray: char === '['
                    });
                    
                    // If opening an array, add a new element index counter
                    if (char === '[') {
                        arrayElementIndices.push(0);
                    }
                    
                    currentLevel++;
                    
                } else if (char === '}' || char === ']') {
                    currentLevel = Math.max(0, currentLevel - 1);
                    
                    // Pop the matching opening bracket to get the same color
                    if (bracketStack.length > 0) {
                        const matchingBracket = bracketStack.pop();
                        brackets.push({ char, level: matchingBracket.level, position: i });
                        
                        // If closing an array, remove its element index counter
                        if (char === ']' && arrayElementIndices.length > 0) {
                            arrayElementIndices.pop();
                        }
                    } else {
                        // Fallback if stack is empty (shouldn't happen with valid JSON)
                        brackets.push({ char, level: currentLevel, position: i });
                    }
                }
            }
            
            if (brackets.length > 0) {
                bracketLevels[lineNumber] = brackets;
            }
        });
        
        return bracketLevels;
    }

    buildCollapsibleMap(lines) {
        const collapsibleRegions = {};
        const bracketStack = [];
        
        lines.forEach((line, index) => {
            const lineNumber = index + 1;
            const trimmedLine = line.trim();
            
            // More robust bracket detection
            // Check for opening brackets that start a new object/array
            const hasOpeningObject = trimmedLine.includes('{') && !this.isInlineObject(trimmedLine);
            const hasOpeningArray = trimmedLine.includes('[') && !this.isInlineArray(trimmedLine);
            
            if (hasOpeningObject) {
                bracketStack.push({
                    lineNumber: lineNumber,
                    char: '{',
                    indentLevel: line.length - line.trimStart().length
                });
            }
            
            if (hasOpeningArray) {
                bracketStack.push({
                    lineNumber: lineNumber,
                    char: '[',
                    indentLevel: line.length - line.trimStart().length
                });
            }
            
            // Check for closing brackets
            const hasClosingObject = (trimmedLine === '}' || trimmedLine === '},');
            const hasClosingArray = (trimmedLine === ']' || trimmedLine === '],');
            
            if (hasClosingObject || hasClosingArray) {
                const closingChar = hasClosingObject ? '}' : ']';
                
                // Find the most recent matching opening bracket
                for (let i = bracketStack.length - 1; i >= 0; i--) {
                    const opening = bracketStack[i];
                    
                    if ((opening.char === '{' && closingChar === '}') ||
                        (opening.char === '[' && closingChar === ']')) {
                        
                        // Only create collapsible region if there's content between brackets
                        if (lineNumber > opening.lineNumber + 1) {
                            // Count items between start and end
                            let itemCount = 0;
                            const isArray = opening.char === '[';
                            
                            if (isArray) {
                                // For arrays, count direct child items
                                let depth = 0;
                                for (let i = opening.lineNumber; i < lineNumber - 1; i++) {
                                    const line = lines[i].trim();
                                    
                                    // Track depth to only count direct children
                                    if (line.includes('{') || line.includes('[')) depth++;
                                    if (line.includes('}') || line.includes(']')) depth--;
                                    
                                    // Count items at depth 1 (direct children of this array)
                                    if (depth === 1) {
                                        // Count opening brackets of direct child objects/arrays
                                        if (line === '{' || line === '[' || line.startsWith('{') || line.startsWith('[')) {
                                            itemCount++;
                                        }
                                        // Count primitive values (strings, numbers, etc) that are direct children
                                        else if (depth === 0 && line.match(/^["'\d\-true\false\null]/)) {
                                            itemCount++;
                                        }
                                    }
                                }
                            } else {
                                // For objects, count properties (lines with colons at the right depth)
                                let depth = 0;
                                for (let i = opening.lineNumber; i < lineNumber - 1; i++) {
                                    const line = lines[i].trim();
                                    
                                    // Count lines with colons at depth 0 (direct properties)
                                    if (depth === 0 && line.includes('":')) {
                                        itemCount++;
                                    }
                                    
                                    // Track depth
                                    if (line.includes('{') || line.includes('[')) depth++;
                                    if (line.includes('}') || line.includes(']')) depth--;
                                }
                            }
                            
                            collapsibleRegions[opening.lineNumber] = {
                                startLine: opening.lineNumber,
                                endLine: lineNumber,
                                type: opening.char === '{' ? 'object' : 'array',
                                collapsed: false,
                                indentLevel: opening.indentLevel,
                                itemCount: itemCount
                            };
                        }
                        
                        // Remove this opening from stack
                        bracketStack.splice(i, 1);
                        break;
                    }
                }
            }
        });
        
        return collapsibleRegions;
    }

    // Helper function to detect inline objects like { "key": "value" }
    isInlineObject(line) {
        const trimmed = line.trim();
        return trimmed.includes('{') && trimmed.includes('}') && 
               trimmed.indexOf('{') < trimmed.indexOf('}');
    }

    // Helper function to detect inline arrays like [ "item1", "item2" ]
    isInlineArray(line) {
        const trimmed = line.trim();
        return trimmed.includes('[') && trimmed.includes(']') && 
               trimmed.indexOf('[') < trimmed.indexOf(']');
    }

    // Details the text view can't see on its own: the array index of each
    // line's value, and the length of its string value. One pass over the data
    // in JSON.stringify's order, into typed arrays indexed by line (-1 = none).
    // Skipped entirely when neither badge is turned on.
    buildLineMeta(data, lineCount) {
        const { showArrayIndices, showStringLength } = this.settings.behavior;
        if (!showArrayIndices && !showStringLength) return null;

        const index = new Int32Array(lineCount + 2).fill(-1);
        const length = new Int32Array(lineCount + 2).fill(-1);
        let line = 0;
        const walk = (value, arrayIndex) => {
            line++;
            if (arrayIndex >= 0) index[line] = arrayIndex;
            if (typeof value === 'string') {
                length[line] = value.length;
                return;
            }
            if (value === null || typeof value !== 'object') return;
            if (Array.isArray(value)) {
                if (value.length === 0) return;
                for (let i = 0; i < value.length; i++) walk(value[i], i);
            } else {
                const keys = Object.keys(value);
                if (keys.length === 0) return;
                for (const key of keys) walk(value[key], -1);
            }
            line++; // the closing bracket
        };
        walk(data, -1);
        return { index, length };
    }

    // What the stats bar reports. Walks the data the same way it's displayed,
    // one line per value plus a closing bracket for anything non-empty.
    jsonStats(data) {
        const stats = { lines: 0, keys: 0, objects: 0, arrays: 0, values: 0, depth: 0 };
        const walk = (value, depth) => {
            stats.lines++;
            if (value === null || typeof value !== 'object') {
                stats.values++;
                return;
            }
            stats.depth = Math.max(stats.depth, depth);
            const isArray = Array.isArray(value);
            if (isArray) stats.arrays++;
            else stats.objects++;
            const children = isArray ? value : Object.values(value);
            if (!isArray) stats.keys += children.length;
            if (children.length === 0) return;
            for (const child of children) walk(child, depth + 1);
            stats.lines++; // the closing bracket
        };
        walk(data, 1);
        return stats;
    }

    formatBytes(bytes) {
        if (bytes < 1024) return `${bytes} B`;
        if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
        return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
    }

    // The JSONPath of a displayed line, or null past the end of the document.
    // A closing bracket belongs to its container. Found by walking on each
    // click, so large files don't keep a path for every line in memory.
    pathForLine(data, target) {
        const parts = ['$'];
        let line = 0;
        const walk = (value) => {
            if (++line === target) return true;
            if (value === null || typeof value !== 'object') return false;
            const isArray = Array.isArray(value);
            const keys = isArray ? value.keys() : Object.keys(value);
            let empty = true;
            for (const key of keys) {
                empty = false;
                parts.push(isArray ? `[${key}]`
                    : /^[A-Za-z_$][\w$]*$/.test(key) ? `.${key}` : `[${JSON.stringify(key)}]`);
                if (walk(value[key])) return true;
                parts.pop();
            }
            return !empty && ++line === target;
        };
        return walk(data) ? parts.join('') : null;
    }

    updateStatusBar() {
        const bar = document.getElementById('statusBar');
        const tab = this.getActiveTab();
        const { showStatsBar, showPathDisplay } = this.settings.behavior;
        if (!this.hasDocument(tab) || tab.editing || (!showStatsBar && !showPathDisplay)) {
            bar.hidden = true;
            this.setMoreAppsOpen?.(false);
            return;
        }

        // Counted once per document, and a line number means nothing in a new one
        if (tab.statsFor !== tab.jsonData) {
            tab.statsFor = tab.jsonData;
            tab.stats = this.jsonStats(tab.jsonData);
            tab.selectedLine = null;
        }

        bar.hidden = false;
        document.getElementById('statusBarPath').hidden = !showPathDisplay;
        const statsElement = document.getElementById('statusBarStats');
        statsElement.hidden = !showStatsBar;
        if (showStatsBar) {
            const { lines, keys, objects, arrays, values, depth } = tab.stats;
            const count = (n, word) => `${n.toLocaleString()} ${word}${n === 1 ? '' : 's'}`;
            const parts = [count(lines, 'line'), count(keys, 'key'), count(objects, 'object'),
                count(arrays, 'array'), count(values, 'value'), `depth ${depth.toLocaleString()}`];
            if (tab.content != null) parts.push(this.formatBytes(new Blob([tab.content]).size));
            statsElement.textContent = parts.join(' · ');
        }
        this.showSelectedPath(tab);
    }

    showSelectedPath(tab) {
        const path = tab.selectedLine ? this.pathForLine(tab.jsonData, tab.selectedLine) : null;
        tab.selectedPath = path;
        document.getElementById('statusBarPathText').textContent = path || 'Click a line to see its path';
        const button = document.getElementById('statusBarPath');
        button.disabled = !path;
        button.title = path ? 'Copy this path' : '';
    }

    selectLine(tab, lineNumber) {
        tab.selectedLine = lineNumber;
        this.showSelectedPath(tab);
        this.markSelectedLine();
    }

    // Lines are redrawn when scrolling very large files, so this runs after each draw
    markSelectedLine() {
        const tab = this.getActiveTab();
        const previous = document.querySelector('.json-line.selected-line');
        if (previous) previous.classList.remove('selected-line');
        if (!tab || !tab.selectedLine || !this.settings.behavior.showPathDisplay) return;
        const line = document.querySelector(`.json-line[data-line="${tab.selectedLine}"]`);
        if (line) line.classList.add('selected-line');
    }

    async copySelectedPath() {
        const tab = this.getActiveTab();
        if (!tab || !tab.selectedPath) return;
        const text = document.getElementById('statusBarPathText');
        try {
            await navigator.clipboard.writeText(tab.selectedPath);
            text.textContent = 'Copied';
        } catch (error) {
            text.textContent = "Couldn't copy the path";
        }
        setTimeout(() => {
            if (this.getActiveTab() === tab) this.showSelectedPath(tab);
        }, 1200);
    }

    // Adds the "[0]" array index before a line's value and the "(42 chars)"
    // badge after a long string, when those settings are on
    addLineBadges(highlighted, lineNumber) {
        const meta = this.lineMeta;
        if (!meta || lineNumber >= meta.index.length) return highlighted;
        const { showArrayIndices, showStringLength, stringLengthThreshold } = this.settings.behavior;

        const length = meta.length[lineNumber];
        if (showStringLength && length > (stringLengthThreshold || 20)) {
            const start = highlighted.lastIndexOf('<span class="json-string">');
            if (start !== -1) {
                const end = highlighted.indexOf('</span>', start) + '</span>'.length;
                highlighted = highlighted.slice(0, end) +
                    `<span class="json-length-badge">(${length.toLocaleString()} chars)</span>` +
                    highlighted.slice(end);
            }
        }

        const index = meta.index[lineNumber];
        if (showArrayIndices && index >= 0) {
            // After the indentation, which may be drawn as whitespace markers
            const indent = /^(?:\s|<span class="whitespace-(?:dot|tab)"><\/span>)*/.exec(highlighted)[0];
            highlighted = indent + `<span class="json-array-index">[${index}]</span>` + highlighted.slice(indent.length);
        }
        return highlighted;
    }

    highlightJsonLine(line, lineNumber) {
        let highlighted = this.escapeHtml(line);
        
        // Track what we've already processed to avoid double-processing
        const processedRanges = [];
        
        // First, find all quoted strings and their positions
        const strings = [];
        let stringMatch;
        const findStringsRegex = /&quot;((?:[^&]|&(?!quot;))*)&quot;/g;
        
        while ((stringMatch = findStringsRegex.exec(highlighted)) !== null) {
            strings.push({
                start: stringMatch.index,
                end: stringMatch.index + stringMatch[0].length,
                content: stringMatch[1],
                fullMatch: stringMatch[0],
                // Check if this is a key (followed by colon)
                isKey: highlighted.substring(stringMatch.index + stringMatch[0].length).match(/^\s*:/) !== null
            });
        }
        
        // Build the highlighted string by processing each part
        let result = '';
        let lastPos = 0;
        
        for (const str of strings) {
            // Add non-string content before this string
            if (str.start > lastPos) {
                let nonStringPart = highlighted.substring(lastPos, str.start);
                // Apply syntax highlighting to non-string parts
                nonStringPart = nonStringPart.replace(/\b(-?\d+\.?\d*)\b/g, '<span class="json-number">$1</span>');
                nonStringPart = nonStringPart.replace(/\b(true|false)\b/g, '<span class="json-boolean">$1</span>');
                nonStringPart = nonStringPart.replace(/\bnull\b/g, '<span class="json-null">null</span>');
                result += nonStringPart;
            }
            
            // Add the string itself with appropriate highlighting
            if (str.isKey) {
                result += `<span class="json-key">&quot;${str.content}&quot;</span>`;
            } else {
                result += `<span class="json-string">&quot;${str.content}&quot;</span>`;
            }
            
            lastPos = str.end;
        }
        
        // Add any remaining content
        if (lastPos < highlighted.length) {
            let remaining = highlighted.substring(lastPos);
            remaining = remaining.replace(/\b(-?\d+\.?\d*)\b/g, '<span class="json-number">$1</span>');
            remaining = remaining.replace(/\b(true|false)\b/g, '<span class="json-boolean">$1</span>');
            remaining = remaining.replace(/\bnull\b/g, '<span class="json-null">null</span>');
            result += remaining;
        }
        
        highlighted = result;
        
        // Apply whitespace visualization to the entire line if enabled
        // This needs to be done after syntax highlighting but before search highlighting
        if (this.settings.behavior.showWhitespace) {
            // Simple approach: Just add whitespace to leading spaces (indentation)
            // This is the most common use case for JSON
            const leadingSpaces = highlighted.match(/^(\s*)/);
            if (leadingSpaces && leadingSpaces[1]) {
                const spaces = leadingSpaces[1];
                const visualized = spaces
                    .replace(/ /g, '<span class="whitespace-dot"></span>')
                    .replace(/\t/g, '<span class="whitespace-tab"></span>');
                highlighted = visualized + highlighted.substring(spaces.length);
            }
            
            // Also handle spaces between elements (after commas, colons, etc)
            // but not inside strings
            highlighted = highlighted.replace(/([:,\[\]{}])\s+/g, (match, punctuation) => {
                const spaces = match.substring(1);
                const visualized = spaces
                    .replace(/ /g, '<span class="whitespace-dot"></span>')
                    .replace(/\t/g, '<span class="whitespace-tab"></span>');
                return punctuation + visualized;
            });
        }
        
        // Highlight brackets
        if (this.settings.behavior.rainbowBrackets && this.bracketLevels && this.bracketLevels[lineNumber]) {
            // Rainbow brackets - replace each bracket with its level color
            const brackets = this.bracketLevels[lineNumber];
            let bracketIndex = 0;
            
            highlighted = highlighted.replace(/[{}\[\]]/g, (match) => {
                if (bracketIndex < brackets.length) {
                    const bracket = brackets[bracketIndex];
                    const bracketClass = match === '{' || match === '}' ? 'json-object-bracket' : 'json-array-bracket';
                    const levelClass = `bracket-level-${bracket.level % 8}`;
                    bracketIndex++;
                    return `<span class="${bracketClass} ${levelClass}">${match}</span>`;
                }
                return match;
            });
        } else {
            // Standard bracket highlighting
            highlighted = highlighted.replace(/[\[\]]/g, '<span class="json-array-bracket">$&</span>');
            highlighted = highlighted.replace(/[{}]/g, '<span class="json-object-bracket">$&</span>');
        }
        
        // Add type badges for collapsed regions
        if (this.collapsibleRegions && this.collapsibleRegions[lineNumber] && this.collapsibleRegions[lineNumber].collapsed) {
            const region = this.collapsibleRegions[lineNumber];
            const badgeClass = region.type === 'array' ? 'array-badge' : 'object-badge';
            const badgeText = region.type === 'array' ? `[${region.itemCount}]` : `{${region.itemCount}}`;
            
            // Insert badge after the opening bracket
            const bracketChar = region.type === 'array' ? '\\[' : '\\{';
            highlighted = highlighted.replace(new RegExp(`(<span[^>]*>${bracketChar}</span>)`), `$1<span class="type-badge ${badgeClass}">${badgeText}</span>`);
        }
        
        highlighted = this.addLineBadges(highlighted, lineNumber);

        // Then apply search highlighting on top
        if (this.currentSearchQuery && this.searchResults) {
            const lineMatches = this.searchResults.filter(result => result.lineNumber === lineNumber);
            
            if (lineMatches.length > 0) {
                const searchRegex = new RegExp(`(${this.escapeRegex(this.currentSearchQuery)})`, 'gi');
                
                if (this.currentSearchType === 'key') {
                    // Only highlight within json-key spans
                    highlighted = highlighted.replace(/<span class="json-key">([^<]+)<\/span>/g, (match, keyContent) => {
                        // Remove quotes before searching
                        const innerContent = keyContent.replace(/^&quot;|&quot;$/g, '');
                        if (innerContent.toLowerCase().includes(this.currentSearchQuery.toLowerCase())) {
                            const highlightedInner = innerContent.replace(searchRegex, '<span class="search-highlight">$1</span>');
                            return `<span class="json-key">&quot;${highlightedInner}&quot;</span>`;
                        }
                        return match;
                    });
                } else if (this.currentSearchType === 'value') {
                    // Highlight in all spans except json-key
                    const patterns = [
                        { regex: /<span class="json-string">([^<]+)<\/span>/g, class: 'json-string' },
                        { regex: /<span class="json-number">([^<]+)<\/span>/g, class: 'json-number' },
                        { regex: /<span class="json-boolean">([^<]+)<\/span>/g, class: 'json-boolean' },
                        { regex: /<span class="json-null">([^<]+)<\/span>/g, class: 'json-null' }
                    ];
                    
                    patterns.forEach(pattern => {
                        highlighted = highlighted.replace(pattern.regex, (match, content) => {
                            // Remove quotes from content for string values before searching
                            let searchContent = content;
                            if (pattern.class === 'json-string') {
                                searchContent = content.replace(/^&quot;|&quot;$/g, '');
                            }
                            
                            // Check if this content contains our search term
                            if (searchContent.toLowerCase().includes(this.currentSearchQuery.toLowerCase())) {
                                // For strings, we need to highlight within the quotes
                                if (pattern.class === 'json-string') {
                                    const innerContent = content.replace(/^&quot;|&quot;$/g, '');
                                    const highlightedInner = innerContent.replace(searchRegex, '<span class="search-highlight">$1</span>');
                                    return `<span class="${pattern.class}">&quot;${highlightedInner}&quot;</span>`;
                                } else {
                                    const highlightedContent = content.replace(searchRegex, '<span class="search-highlight">$1</span>');
                                    return `<span class="${pattern.class}">${highlightedContent}</span>`;
                                }
                            }
                            return match; // Return unchanged if no search match
                        });
                    });
                } else {
                    // Both - highlight in all content
                    const allPatterns = [
                        { regex: /<span class="json-key">([^<]+)<\/span>/g, class: 'json-key' },
                        { regex: /<span class="json-string">([^<]+)<\/span>/g, class: 'json-string' },
                        { regex: /<span class="json-number">([^<]+)<\/span>/g, class: 'json-number' },
                        { regex: /<span class="json-boolean">([^<]+)<\/span>/g, class: 'json-boolean' },
                        { regex: /<span class="json-null">([^<]+)<\/span>/g, class: 'json-null' }
                    ];
                    
                    allPatterns.forEach(pattern => {
                        highlighted = highlighted.replace(pattern.regex, (match, content) => {
                            // Remove quotes from content for string values before searching
                            let searchContent = content;
                            if (pattern.class === 'json-string' || pattern.class === 'json-key') {
                                searchContent = content.replace(/^&quot;|&quot;$/g, '');
                            }
                            
                            // Check if this content contains our search term
                            if (searchContent.toLowerCase().includes(this.currentSearchQuery.toLowerCase())) {
                                // For strings and keys, we need to highlight within the quotes
                                if (pattern.class === 'json-string' || pattern.class === 'json-key') {
                                    const innerContent = content.replace(/^&quot;|&quot;$/g, '');
                                    const highlightedInner = innerContent.replace(searchRegex, '<span class="search-highlight">$1</span>');
                                    return `<span class="${pattern.class}">&quot;${highlightedInner}&quot;</span>`;
                                } else {
                                    const highlightedContent = content.replace(searchRegex, '<span class="search-highlight">$1</span>');
                                    return `<span class="${pattern.class}">${highlightedContent}</span>`;
                                }
                            }
                            return match; // Return unchanged if no search match
                        });
                    });
                }
            }
        }
        
        return highlighted;
    }
    
    escapeRegex(string) {
        return string.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    }

    applyBasicSyntaxHighlighting(jsonText) {
        // For now, just return the plain JSON with minimal highlighting
        let highlighted = this.escapeHtml(jsonText);
        
        // Simple highlighting without complex regex
        highlighted = highlighted.replace(/&quot;([^&]+)&quot;\s*:/g, '<span class="json-key">&quot;$1&quot;</span>:');
        highlighted = highlighted.replace(/&quot;([^&]+)&quot;/g, '<span class="json-string">&quot;$1&quot;</span>');
        highlighted = highlighted.replace(/\b(-?\d+\.?\d*)\b/g, '<span class="json-number">$1</span>');
        highlighted = highlighted.replace(/\b(true|false)\b/g, '<span class="json-boolean">$1</span>');
        highlighted = highlighted.replace(/\bnull\b/g, '<span class="json-null">null</span>');
        highlighted = highlighted.replace(/[\[\]]/g, '<span class="json-array-bracket">$&</span>');
        highlighted = highlighted.replace(/[{}]/g, '<span class="json-object-bracket">$&</span>');
        
        return highlighted;
    }

    generateLineNumbers(jsonData, hideNumbers = false) {
        if (jsonData === undefined) return '';
        // Generate line numbers based on actual JSON lines
        const jsonText = JSON.stringify(jsonData, null, this.settings.behavior.indentSize || 2);
        const lines = jsonText.split('\n');
        
        // Generate line numbers with toggle buttons for collapsible regions
        const lineNumbersHtml = lines.map((_, index) => {
            const lineNumber = index + 1;
            const hasToggle = this.collapsibleRegions && this.collapsibleRegions[lineNumber];
            
            // Check if this line number should be hidden due to collapsed region
            let isHidden = false;
            for (const startLine in this.collapsibleRegions) {
                const region = this.collapsibleRegions[startLine];
                if (region.collapsed && lineNumber > parseInt(startLine) && lineNumber <= region.endLine) {
                    isHidden = true;
                    break;
                }
            }
            
            const hiddenClass = isHidden ? ' json-line-hidden' : '';
            
            if (hasToggle) {
                const region = this.collapsibleRegions[lineNumber];
                const toggleIcon = region.collapsed ? '▶' : '▼';
                const collapsedClass = region.collapsed ? ' collapsed-region' : '';
                const numberDisplay = hideNumbers ? '' : `<span class="line-num">${lineNumber}</span>`;
                return `<div class="line-number-with-toggle${hiddenClass}${collapsedClass}" data-line="${lineNumber}">
                    <button class="gutter-toggle" data-line="${lineNumber}">${toggleIcon}</button>
                    ${numberDisplay}
                </div>`;
            } else {
                const numberDisplay = hideNumbers ? '' : `<span class="line-num">${lineNumber}</span>`;
                return `<div class="line-number${hiddenClass}" data-line="${lineNumber}">${numberDisplay}</div>`;
            }
        }).join('');
        
        return lineNumbersHtml;
    }

    escapeHtml(text) {
        const div = document.createElement('div');
        div.textContent = text;
        // textContent/innerHTML doesn't escape quotes, so we need to do it manually
        let escaped = div.innerHTML.replace(/"/g, '&quot;');
        
        // Don't add whitespace spans here - we'll do it selectively later
        // to avoid breaking string content
        
        return escaped;
    }

    // Shows content in the given tab, or the active one. Resolves to false if
    // the user decides not to open a large file.
    async loadJsonContent(content, title = 'Untitled', tab = null) {
        if (!tab) {
            if (!this.activeTabId) this.createNewTab();
            tab = this.getActiveTab();
            if (!tab) return false;
        }

        // Check file size
        const sizeInMB = new Blob([content]).size / (1024 * 1024);
        if (sizeInMB > 10) {
            const proceed = await confirm(`This file is ${sizeInMB.toFixed(2)} MB. Large files may take time to process. Continue?`);
            if (!proceed) return false;
        }

        tab.baseTitle = title;
        tab.dirty = false;
        tab.editorScroll = undefined;
        // Saving writes these back, so a CRLF file stays CRLF
        tab.lineEnding = content.includes('\r\n') ? '\r\n' : '\n';
        // JSON, JSON Lines, JSON with comments or JSON5, by file name or content.
        // Invalid documents open as text so they can be fixed.
        tab.content = content;
        this.applyDocument(tab, JsonFormats.parseDocument(content, title));
        this.setTabTitle(tab);

        this.updateTabsUI();
        this.updateContentUI();
        return true;
    }

    // Pasted text and files opened without the backend get a tab of their
    // own, so they never replace another document or save over its file.
    // An empty Untitled tab is used rather than adding another.
    async openInNewTab(content, title) {
        const tab = this.getActiveTab();
        if (!tab || tab.content != null || tab.filePath) this.createNewTab();
        return this.loadJsonContent(content, title);
    }

    showFileDialog() {
        if (window.nativeAPI && window.nativeAPI.showOpenDialog) {
            // Use the native file dialog for proper encoding detection
            window.nativeAPI.showOpenDialog();
        } else {
            // Fallback when running as a plain web page (like web preview)
            const input = document.createElement('input');
            input.type = 'file';
            input.accept = '.json,application/json';
            input.onchange = (e) => {
                const file = e.target.files[0];
                if (file) {
                    const reader = new FileReader();
                    reader.onload = (e) => {
                        this.openInNewTab(e.target.result, file.name);
                    };
                    reader.readAsText(file);
                }
            };
            input.click();
        }
    }

    showPasteModal() {
        document.getElementById('jsonInputModal').classList.add('active');
        document.getElementById('jsonInput').focus();
    }

    hidePasteModal() {
        document.getElementById('jsonInputModal').classList.remove('active');
        document.getElementById('jsonInput').value = '';
    }

    async loadJsonFromInput() {
        const content = document.getElementById('jsonInput').value.trim();
        if (content) {
            this.hidePasteModal();
            // Pasted JSON exists nowhere else until it's saved, so closing it asks first
            if (await this.openInNewTab(content, 'Pasted JSON')) this.markDirty(this.getActiveTab());
        }
    }

    async validateCurrentTab() {
        const tab = this.getActiveTab();
        if (!tab || !tab.content) return;

        const doc = this.parseForTab(tab, tab.content);
        const label = JsonFormats.LABELS[doc.format];
        if (doc.error) {
            const problem = await this.findProblem(tab.content, doc.format);
            const where = problem && problem.line ? ` (line ${problem.line}, column ${problem.column})` : '';
            alert(`\u2717 Invalid ${label}: ${problem ? problem.message : doc.error.message}${where}`);
            return;
        }
        const unreadable = doc.invalid ? doc.invalid.length : 0;
        alert(unreadable
            ? `\u2713 Valid ${label}, except ${unreadable.toLocaleString()} ${unreadable === 1 ? 'line' : 'lines'} that couldn't be read`
            : `\u2713 Valid ${label}`);
    }

    formatCurrentTab() {
        return this.reformatCurrentTab(2);
    }

    minifyCurrentTab() {
        return this.reformatCurrentTab(0);
    }

    // Rewrites the document's text rather than the parsed data, so numbers
    // too long or too large for JavaScript are kept exactly as written
    async reformatCurrentTab(indent) {
        const activeTab = this.getActiveTab();
        if (!activeTab) return;
        // Apply what's in the editor first, so edits aren't formatted away
        if (activeTab.editing) this.finishEditing(activeTab);
        if (activeTab.editing || !this.hasDocument(activeTab) || !(await this.canReformat(activeTab))) return;

        const text = JsonFormats.toPlainJson(activeTab.content, activeTab.format, indent);
        // The generated text is LF-only; keep saving with the file's own line endings
        const lineEnding = activeTab.lineEnding;
        if (!(await this.loadJsonContent(text, activeTab.baseTitle, activeTab))) return;
        activeTab.lineEnding = lineEnding;
        this.markDirty(activeTab);
    }

    getActiveTab() {
        return this.tabs.find(tab => tab.id === this.activeTabId);
    }

    // Whether jsonData holds a document. The data itself can't tell, as a file
    // may be just 0, false or null, and isValid follows the text being edited
    hasDocument(tab) {
        return Boolean(tab?.loaded);
    }

    applyDocument(tab, doc) {
        tab.format = doc.format;
        tab.formatInfo = { records: doc.records, invalid: doc.invalid || [], nonFinite: doc.nonFinite || 0 };
        if (doc.error) {
            tab.jsonData = null;
            tab.loaded = false;
            tab.isValid = false;
            tab.error = doc.error.message;
            tab.editing = true;
        } else {
            tab.jsonData = doc.data;
            tab.loaded = true;
            tab.isValid = true;
            tab.error = null;
            tab.editing = false;
        }
    }

    // Re-reads text in the tab's format. Plain JSON is detected again, so
    // adding comments to a .json file makes it JSON with comments.
    parseForTab(tab, text) {
        const name = tab.format && tab.format !== 'json' ? `document.${tab.format}` : tab.baseTitle;
        return JsonFormats.parseDocument(text, name);
    }

    findProblem(text, format) {
        const checkJson = window.nativeAPI && window.nativeAPI.checkJson;
        return JsonFormats.findProblem(text, format || 'json', checkJson);
    }

    // Format and Minify work on one JSON document, so they can't keep
    // JSON Lines' one-record-per-line shape or JSONC/JSON5 comments
    async canReformat(tab) {
        if (tab.format === 'jsonl') {
            alert('JSON Lines files keep one record per line, so they can\'t be formatted or minified as a single document.');
            return false;
        }
        if (tab.formatInfo && tab.formatInfo.nonFinite) {
            alert('This JSON5 document contains NaN or Infinity, which plain JSON can\'t represent, so it can\'t be formatted or minified without changing those values.');
            return false;
        }
        if (tab.format === 'jsonc' || tab.format === 'json5') {
            return await confirm(`This turns the ${JsonFormats.LABELS[tab.format]} document into plain JSON, which removes its comments. Continue?`);
        }
        return true;
    }

    createFormatBanner(tab) {
        const banner = document.createElement('div');
        banner.className = 'format-banner';
        const label = JsonFormats.LABELS[tab.format];
        let text;
        if (tab.format === 'jsonl') {
            const records = tab.formatInfo.records || 0;
            text = `${label}: ${records.toLocaleString()} ${records === 1 ? 'record' : 'records'}, each labeled with its line in the file.`;
            const invalid = tab.formatInfo.invalid;
            if (invalid.length) {
                const lines = invalid.slice(0, 5).map(item => item.line.toLocaleString()).join(', ') + (invalid.length > 5 ? ', ...' : '');
                const one = invalid.length === 1;
                text += ` ${invalid.length.toLocaleString()} ${one ? 'line' : 'lines'} couldn't be read and ${one ? 'is' : 'are'} shown as text ` +
                    `(${one ? 'line' : 'lines'} ${lines}). Use Edit JSON to fix ${one ? 'it' : 'them'}.`;
                banner.classList.add('warning');
            }
        } else if (tab.format === 'jsonc') {
            text = `${label}: the tree shows the data only. Use Edit JSON to see or change the comments.`;
        } else {
            text = `${label}: the tree shows the data as plain JSON. Use Edit JSON to see the original.`;
            if (tab.formatInfo.nonFinite) {
                text += ' NaN and Infinity values are shown in quotes, since plain JSON has no way to write them.';
            }
        }
        banner.textContent = text;
        return banner;
    }

    setTabTitle(tab) {
        tab.title = tab.baseTitle + (tab.isValid === false ? ' (Invalid)' : '') + (tab.dirty ? ' \u2022' : '');
    }

    markDirty(tab) {
        if (tab.dirty) return;
        tab.dirty = true;
        this.setTabTitle(tab);
        this.updateTabsUI();
    }

    editCurrentTab() {
        const tab = this.getActiveTab();
        if (!tab || (tab.content == null && tab.jsonData === undefined)) return;
        if (tab.content == null) tab.content = JSON.stringify(tab.jsonData, null, 2);
        if (!this.fitsInEditor(tab.content)) {
            alert(`"${tab.baseTitle}" is too large to edit in JSONinja (the limit is ${EDITOR_MAX_LINES.toLocaleString()} lines or 2 MB).`);
            return;
        }
        tab.editing = true;
        tab.editorScroll = 0;
        this.updateContentUI();
    }

    // Leaves the editor once the text is valid and shows it as a tree again
    finishEditing(tab) {
        const doc = this.parseForTab(tab, tab.content);
        if (doc.error) return;
        this.applyDocument(tab, doc);
        this.setTabTitle(tab);
        this.updateTabsUI();
        this.updateContentUI();
    }

    // Returns true once everything in the tab is on disk
    async saveTab(tab) {
        if (!tab || tab.content == null || !window.nativeAPI || !window.nativeAPI.saveFile) return false;
        if (tab.filePath && !tab.dirty) return true;

        const snapshot = tab.content;
        const content = tab.lineEnding === '\r\n' ? snapshot.replace(/\r?\n/g, '\r\n') : snapshot;
        let result;
        if (tab.filePath) {
            result = await window.nativeAPI.saveFile({ filePath: tab.filePath, content });
        } else {
            const suggestedName = /\.json$/i.test(tab.baseTitle) ? tab.baseTitle : 'untitled.json';
            result = await window.nativeAPI.saveFileAs({ content, suggestedName });
            if (result.success && !result.saved) return false; // cancelled
            if (result.success) {
                tab.filePath = result.saved.filePath;
                tab.baseTitle = result.saved.fileName;
            }
        }
        if (!result.success) {
            alert(`Couldn't save "${tab.baseTitle}": ${result.error}`);
            return false;
        }

        // Saved files are always UTF-8, whatever encoding they were read with.
        // Anything typed while the save was running still needs saving.
        tab.dirty = tab.content !== snapshot;
        tab.encoding = 'utf-8';
        tab.hasEncodingIssues = false;
        tab.wasAutoDetected = false;
        this.setTabTitle(tab);
        this.updateTabsUI();
        if (tab.onSaved) tab.onSaved();
        return !tab.dirty;
    }

    // The backend only asks when a tab has unsaved changes; otherwise the
    // window closes straight away
    async confirmQuit() {
        if (this.quitting) return;
        this.quitting = true;
        try {
            if (await this.settleUnsaved()) await window.nativeAPI.quit();
        } finally {
            this.quitting = false;
        }
    }

    // Before JSONinja closes, offers to save or discard unsaved changes.
    // Resolves to true once it's fine to close.
    async settleUnsaved() {
        const unsaved = this.tabs.filter(tab => tab.dirty);
        if (!unsaved.length) return true;
        const choice = await window.nativeAPI.confirmClose(unsaved.map(tab => tab.baseTitle));
        if (choice === 'cancel') return false;
        if (choice === 'save') {
            for (const tab of unsaved) {
                // Show each one, so a Save As dialog is clearly for it
                this.switchToTab(tab.id);
                if (!(await this.saveTab(tab))) return false;
            }
            // A tab that wasn't in the list may have been edited while saving
            return this.settleUnsaved();
        }
        return true;
    }

    // A plain-text editor for fixing invalid JSON or editing any document.
    // The error line is marked by a band drawn behind the transparent textarea.
    // For documents too big to edit: the lines around the problem, read-only
    async renderProblemExcerpt(tab, contentDiv) {
        const view = document.createElement('div');
        view.className = 'json-editor';
        const bar = document.createElement('div');
        bar.className = 'editor-bar';
        const status = document.createElement('span');
        status.className = 'editor-status';
        status.setAttribute('role', 'status');
        status.textContent = 'Checking...';
        bar.appendChild(status);
        const note = document.createElement('div');
        note.className = 'editor-note';
        const lines = document.createElement('div');
        lines.className = 'editor-excerpt';
        view.append(bar, note, lines);
        contentDiv.appendChild(view);

        const text = tab.content || '';
        const total = countLines(text);
        const problem = await this.findProblem(text, tab.format);
        if (problem) {
            const where = problem.line ? ` (line ${problem.line}, column ${problem.column})` : '';
            status.textContent = `\u2717 ${problem.message}${where}`;
            status.className = 'editor-status invalid';
        } else {
            status.textContent = `\u2713 Valid ${JsonFormats.LABELS[tab.format || 'json']}`;
            status.className = 'editor-status valid';
        }

        const center = (problem && problem.line) || 1;
        const first = Math.max(1, center - EXCERPT_CONTEXT);
        const last = Math.min(total, center + EXCERPT_CONTEXT);
        const size = `${total.toLocaleString()} ${total === 1 ? 'line' : 'lines'}, ${(text.length / 1048576).toFixed(1)} MB`;
        const shown = first === last
            ? `line ${first.toLocaleString()}`
            : `lines ${first.toLocaleString()}\u2013${last.toLocaleString()}`;
        note.textContent = `This file is too large to edit in JSONinja (${size}; the limit is ` +
            `${EDITOR_MAX_LINES.toLocaleString()} lines or 2 MB). Showing ${shown}; fix it in a text editor and reopen it.`;

        let errorRow = null;
        sliceLines(text, first, last).forEach((line, i) => {
            const number = first + i;
            const isError = problem && number === problem.line;
            const row = document.createElement('div');
            row.className = isError ? 'excerpt-line error' : 'excerpt-line';
            const num = document.createElement('span');
            num.className = 'excerpt-num';
            num.textContent = String(number);
            const code = document.createElement('span');
            code.className = 'excerpt-text';
            // Very long lines (minified files) show a window around the error
            code.textContent = clipLine(line, isError ? problem.column : 1);
            row.append(num, code);
            lines.appendChild(row);
            if (isError) errorRow = row;
        });
        if (errorRow) errorRow.scrollIntoView({ block: 'center' });
    }

    // A browser textarea slows to a crawl past ~20,000 lines or a few MB on one line
    fitsInEditor(text) {
        return text.length <= EDITOR_MAX_CHARS && countLines(text) <= EDITOR_MAX_LINES;
    }

    renderEditor(tab, contentDiv) {
        if (!this.fitsInEditor(tab.content || '')) {
            this.renderProblemExcerpt(tab, contentDiv);
            return;
        }
        const editor = document.createElement('div');
        editor.className = 'json-editor';

        const bar = document.createElement('div');
        bar.className = 'editor-bar';
        const status = document.createElement('span');
        status.className = 'editor-status';
        status.setAttribute('role', 'status');
        const button = (text, onClick) => {
            const btn = document.createElement('button');
            btn.type = 'button';
            btn.className = 'editor-btn';
            btn.textContent = text;
            btn.addEventListener('click', onClick);
            return btn;
        };
        const gotoBtn = button('Go to error', () => goToProblem());
        const viewBtn = button('View formatted', () => this.finishEditing(tab));
        const saveBtn = button(tab.filePath ? 'Save' : 'Save As...', () => this.saveTab(tab));
        saveBtn.hidden = !(window.nativeAPI && window.nativeAPI.saveFile);
        tab.onSaved = () => {
            saveBtn.textContent = 'Save';
        };
        bar.append(status, gotoBtn, viewBtn, saveBtn);

        const body = document.createElement('div');
        body.className = 'editor-body';
        const gutter = document.createElement('div');
        gutter.className = 'editor-gutter';
        gutter.setAttribute('aria-hidden', 'true');
        const gutterLines = document.createElement('div');
        gutter.appendChild(gutterLines);
        const main = document.createElement('div');
        main.className = 'editor-main';
        const band = document.createElement('div');
        band.className = 'editor-error-line';
        band.hidden = true;
        const textarea = document.createElement('textarea');
        textarea.className = 'editor-text';
        textarea.spellcheck = false;
        textarea.wrap = 'off';
        textarea.setAttribute('aria-label', 'JSON text');
        textarea.value = tab.content || '';
        main.append(band, textarea);
        body.append(gutter, main);
        editor.append(bar, body);
        contentDiv.appendChild(editor);

        let problem = null;
        let lineCount = 1;
        const lineHeight = () => parseFloat(getComputedStyle(textarea).lineHeight) || 20;
        const paddingTop = () => parseFloat(getComputedStyle(textarea).paddingTop) || 0;

        const updateLineCount = () => {
            lineCount = countLines(textarea.value);
        };
        // Only the numbers in view are drawn: a few MB can hold millions of lines
        const renderGutter = () => {
            const height = lineHeight();
            const first = Math.max(0, Math.floor((textarea.scrollTop - paddingTop()) / height) - 5);
            const last = Math.min(lineCount, first + Math.ceil(textarea.clientHeight / height) + 10);
            const numbers = [];
            for (let n = first + 1; n <= last; n++) numbers.push(n);
            gutterLines.textContent = numbers.join('\n');
            gutterLines.style.transform = `translateY(${first * height - textarea.scrollTop}px)`;
        };
        const syncScroll = () => {
            renderGutter();
            if (problem && problem.line) {
                band.style.top = `${paddingTop() + (problem.line - 1) * lineHeight() - textarea.scrollTop}px`;
            }
            tab.editorScroll = textarea.scrollTop;
        };
        const goToProblem = () => {
            if (!problem || problem.offset === undefined) return;
            textarea.focus();
            textarea.setSelectionRange(problem.offset, Math.min(problem.offset + 1, textarea.value.length));
            textarea.scrollTop = Math.max(0, (problem.line - 4) * lineHeight());
            syncScroll();
        };
        const check = async () => {
            const text = textarea.value;
            const format = tab.format || 'json';
            let found = await this.findProblem(text, format);
            let label = JsonFormats.LABELS[format];
            // Plain JSON that turns out to be JSON with comments, JSON5 or JSON Lines is fine
            if (found && format === 'json') {
                const doc = JsonFormats.parseDocument(text, tab.baseTitle);
                if (!doc.error) {
                    found = null;
                    label = JsonFormats.LABELS[doc.format];
                }
            }
            if (textarea.value !== text) return; // still typing; a newer check is queued
            problem = found;
            // Keep the tab's "(Invalid)" label in step with the text; JSON Lines
            // with unreadable lines still opens, so it isn't invalid
            const valid = !problem || format === 'jsonl';
            if (tab.isValid !== valid) {
                tab.isValid = valid;
                this.setTabTitle(tab);
                this.updateTabsUI();
            }
            if (problem) {
                const where = problem.line ? ` (line ${problem.line}, column ${problem.column})` : '';
                status.textContent = `\u2717 ${problem.message}${where}`;
                status.className = 'editor-status invalid';
            } else {
                status.textContent = `\u2713 Valid ${label}`;
                status.className = 'editor-status valid';
            }
            gotoBtn.hidden = !(problem && problem.line);
            band.hidden = !(problem && problem.line);
            // JSON Lines can still be viewed with unreadable lines; they're shown as text
            viewBtn.disabled = Boolean(problem) && format !== 'jsonl';
            syncScroll();
        };

        let pending;
        textarea.addEventListener('input', () => {
            tab.content = textarea.value;
            this.markDirty(tab);
            updateLineCount();
            renderGutter();
            clearTimeout(pending);
            // Re-checking a very large document on every pause would lag typing
            pending = setTimeout(check, textarea.value.length > 5000000 ? 1000 : 250);
        });
        textarea.addEventListener('scroll', syncScroll);

        updateLineCount();
        const firstOpen = tab.editorScroll === undefined;
        textarea.scrollTop = tab.editorScroll || 0;
        renderGutter();
        check().then(() => {
            // Jump straight to the problem when an invalid file is first opened
            if (firstOpen && problem) goToProblem();
        });
    }

    // The lines an opened region reveals. Regions closed inside it stay closed,
    // so only their first line appears.
    linesToShow(region) {
        const lines = [];
        for (let i = region.startLine + 1; i <= region.endLine; i++) {
            lines.push(i);
            const nested = this.collapsibleRegions[i];
            if (nested && nested.collapsed) i = nested.endLine;
        }
        return lines;
    }

    // Which lines closed regions hide, indexed by line number
    hiddenLineFlags(lineCount) {
        const hidden = new Uint8Array(lineCount + 2);
        let hiddenUntil = 0;
        for (let line = 1; line <= lineCount; line++) {
            if (line <= hiddenUntil) {
                hidden[line] = 1;
                continue;
            }
            const region = this.collapsibleRegions[line];
            if (region && region.collapsed) hiddenUntil = region.endLine;
        }
        return hidden;
    }

    // The line numbers left once closed regions are taken out, in order
    shownLineNumbers(lineCount) {
        const hidden = this.hiddenLineFlags(lineCount);
        const shown = new Int32Array(lineCount);
        let count = 0;
        for (let line = 1; line <= lineCount; line++) {
            if (!hidden[line]) shown[count++] = line;
        }
        return shown.subarray(0, count);
    }

    // Where a line sits among the shown lines
    rowOfLine(shownLines, lineNumber) {
        let low = 0;
        let high = shownLines.length - 1;
        while (low < high) {
            const middle = (low + high) >> 1;
            if (shownLines[middle] < lineNumber) low = middle + 1;
            else high = middle;
        }
        return low;
    }

    // Builds the regions for a document's lines. Which ones are closed belongs
    // to that tab's document, so it doesn't carry over to other tabs or files.
    prepareRegions(lines, tab = this.getActiveTab()) {
        const regions = this.buildCollapsibleMap(lines);
        if (tab) {
            if (tab.regions && tab.regionsFor === tab.jsonData) {
                Object.keys(regions).forEach(lineNumber => {
                    if (tab.regions[lineNumber]) regions[lineNumber].collapsed = tab.regions[lineNumber].collapsed;
                });
            }
            tab.regions = regions;
            tab.regionsFor = tab.jsonData;
        }
        this.collapsibleRegions = regions;
    }

    toggleRegion(lineNumber) {
        if (!this.collapsibleRegions || !this.collapsibleRegions[lineNumber]) {
            return;
        }
        
        const region = this.collapsibleRegions[lineNumber];
        region.collapsed = !region.collapsed;
        
        
        // Update only the affected lines without full re-render
        this.updateCollapsedRegion(lineNumber, region);
    }
    
    updateCollapsedRegion(lineNumber, region) {
        // Very large files only draw the lines on screen, so they redraw instead
        if (this.virtualView) {
            this.virtualView.refresh();
            return;
        }

        // Update the toggle button icon
        const toggleButton = document.querySelector(`button.gutter-toggle[data-line="${lineNumber}"]`);
        if (toggleButton) {
            toggleButton.textContent = region.collapsed ? '▶' : '▼';
        }
        
        // Update the collapsed indicator on the line
        const jsonLine = document.querySelector(`.json-line[data-line="${lineNumber}"]`);
        const lineNumberDiv = document.querySelector(`.line-number[data-line="${lineNumber}"], .line-number-with-toggle[data-line="${lineNumber}"]`);
        
        if (region.collapsed) {
            // Add collapsed indicators
            if (jsonLine) jsonLine.classList.add('collapsed-region');
            if (lineNumberDiv) lineNumberDiv.classList.add('collapsed-region');
            
            // Hide lines in the collapsed region
            for (let i = region.startLine + 1; i <= region.endLine; i++) {
                const hideLine = document.querySelector(`.json-line[data-line="${i}"]`);
                const hideLineNumber = document.querySelector(`.line-number[data-line="${i}"], .line-number-with-toggle[data-line="${i}"]`);
                if (hideLine) hideLine.classList.add('json-line-hidden');
                if (hideLineNumber) {
                    hideLineNumber.classList.add('json-line-hidden');
                }
            }
            
            // Update type badge if needed
            if (jsonLine && this.settings.behavior.showDataTypes !== false) {
                const badgeClass = region.type === 'array' ? 'array-badge' : 'object-badge';
                const badgeText = region.type === 'array' ? `[${region.itemCount}]` : `{${region.itemCount}}`;
                
                // Check if badge already exists
                let badge = jsonLine.querySelector('.type-badge');
                if (!badge) {
                    // Find the opening bracket and add badge after it
                    const bracketClass = region.type === 'array' ? 'json-array-bracket' : 'json-object-bracket';
                    const bracket = jsonLine.querySelector(`.${bracketClass}`);
                    if (bracket) {
                        badge = document.createElement('span');
                        badge.className = `type-badge ${badgeClass}`;
                        badge.textContent = badgeText;
                        bracket.insertAdjacentElement('afterend', badge);
                    }
                }
            }
        } else {
            // Remove collapsed indicators
            if (jsonLine) jsonLine.classList.remove('collapsed-region');
            if (lineNumberDiv) lineNumberDiv.classList.remove('collapsed-region');
            
            // Show lines in the expanded region
            for (const i of this.linesToShow(region)) {
                const showLine = document.querySelector(`.json-line[data-line="${i}"]`);
                const showLineNumber = document.querySelector(`.line-number[data-line="${i}"], .line-number-with-toggle[data-line="${i}"]`);
                if (showLine) showLine.classList.remove('json-line-hidden');
                if (showLineNumber) {
                    showLineNumber.classList.remove('json-line-hidden');
                }
            }
            
            // Remove type badge
            if (jsonLine) {
                const badge = jsonLine.querySelector('.type-badge');
                if (badge) badge.remove();
            }
        }
    }


    expandAll() {
        if (!this.collapsibleRegions) {
            return;
        }
        
        // Expand all regions
        let hasChanges = false;
        Object.keys(this.collapsibleRegions).forEach(lineNumber => {
            const region = this.collapsibleRegions[lineNumber];
            if (region.collapsed) {
                region.collapsed = false;
                hasChanges = true;
            }
        });
        
        if (hasChanges) {
            this.updateActiveTabView();
        } else {
        }
    }

    collapseAll() {
        if (!this.collapsibleRegions) {
            return;
        }
        
        // Collapse all regions
        let hasChanges = false;
        Object.keys(this.collapsibleRegions).forEach(lineNumber => {
            const region = this.collapsibleRegions[lineNumber];
            if (!region.collapsed) {
                region.collapsed = true;
                hasChanges = true;
            }
        });
        
        if (hasChanges) {
            this.updateActiveTabView();
        } else {
        }
    }

    toggleFullscreen() {
        const app = document.getElementById('app');
        app.classList.toggle('app-fullscreen');

        // Update button text
        const btn = document.getElementById('fullscreenBtn');
        if (app.classList.contains('app-fullscreen')) {
            btn.textContent = 'Exit Full Screen (F11)';
        } else {
            btn.textContent = 'Full Screen (F11)';
        }
    }

    toggleSearch() {
        const searchContainer = document.getElementById('searchContainer');
        if (searchContainer.classList.contains('active')) {
            this.hideSearch();
        } else {
            this.showSearch();
        }
    }

    showSearch() {
        document.getElementById('searchContainer').classList.add('active');
        document.getElementById('searchInput').focus();
    }

    hideSearch() {
        document.getElementById('searchContainer').classList.remove('active');
        this.clearSearchHighlights();
    }

    performSearch() {
        const query = document.getElementById('searchInput').value.trim();
        const searchType = document.querySelector('input[name="searchType"]:checked').value;

        if (!query) {
            this.clearSearchHighlights();
            this.updateSearchResults(0, 0);
            return;
        }

        const activeTab = this.tabs.find(tab => tab.id === this.activeTabId);
        if (!this.hasDocument(activeTab)) return;

        // Store search query for highlighting during render
        this.currentSearchQuery = query;
        this.currentSearchType = searchType;
        
        const keyFilter = searchType === 'value' ? this.parseKeyFilter(document.getElementById('searchKeys').value) : null;
        this.searchResults = this.findMatchesInLines(activeTab.jsonData, query, searchType, keyFilter);
        this.updateSearchResults(this.searchResults.length, this.searchResults.length > 0 ? 1 : 0);
        
        // Re-render to apply search highlighting
        this.updateActiveTabView();
        
        // Restore focus to whichever search box was being typed in after re-render
        const typingIn = document.activeElement && document.activeElement.id === 'searchKeys' ? 'searchKeys' : 'searchInput';
        setTimeout(() => {
            const box = document.getElementById(typingIn);
            if (box && document.activeElement !== box) {
                box.focus();
                // Restore cursor position
                const cursorPos = box.value.length;
                box.setSelectionRange(cursorPos, cursorPos);
            }
        }, 0);

        if (this.searchResults.length > 0) {
            this.currentSearchIndex = 0;
            // Use setTimeout to ensure render completes before scrolling
            setTimeout(() => {
                this.scrollToSearchResult(0);
            }, 50);
        }
    }

    // "name, email" -> Set { "name", "email" }; empty means no filter
    parseKeyFilter(text) {
        const keys = text.split(',').map(k => k.trim().toLowerCase()).filter(Boolean);
        return keys.length ? new Set(keys) : null;
    }

    // The key each line of the pretty-printed JSON belongs to. Array items
    // and closing brackets belong to the key that holds them.
    buildLineKeys(data) {
        const lineKeys = [];
        let line = 0;
        const walk = (value, key) => {
            lineKeys[++line] = key;
            if (value === null || typeof value !== 'object') return;
            const children = Array.isArray(value)
                ? value.map(item => [key, item])
                : Object.keys(value).map(k => [k, value[k]]);
            if (children.length === 0) return;
            children.forEach(([childKey, child]) => walk(child, childKey));
            lineKeys[++line] = key;
        };
        walk(data, undefined);
        return lineKeys;
    }

    findMatchesInLines(data, query, searchType, keyFilter = null) {
        const matches = [];
        const searchQuery = query.toLowerCase();
        const jsonText = JSON.stringify(data, null, 2);
        const lines = jsonText.split('\n');
        
        lines.forEach((line, index) => {
            const lineNumber = index + 1;
            const lineLower = line.toLowerCase();
            
            if (searchType === 'key' || searchType === 'both') {
                // Look for keys (strings followed by colon)
                const keyMatch = line.match(/"([^"]+)":/);
                if (keyMatch && keyMatch[1].toLowerCase().includes(searchQuery)) {
                    matches.push({
                        lineNumber: lineNumber,
                        type: 'key',
                        value: keyMatch[1],
                        column: line.indexOf(keyMatch[0])
                    });
                }
            }
            
            if (searchType === 'value' || searchType === 'both') {
                // Look for string values
                const valueMatches = line.matchAll(/"([^"]+)"/g);
                for (const match of valueMatches) {
                    // Skip if this is a key (followed by colon)
                    const afterMatch = line.substring(match.index + match[0].length);
                    if (!afterMatch.match(/^\s*:/)) {
                        if (match[1].toLowerCase().includes(searchQuery)) {
                            matches.push({
                                lineNumber: lineNumber,
                                type: 'value',
                                value: match[1],
                                column: match.index
                            });
                        }
                    }
                }
                
                // Look for non-string values (numbers, booleans, null)
                // More specific patterns to avoid duplicates
                const patterns = [
                    // After a colon, or on their own line as array items
                    /(?:^\s*|:\s*)(true|false|null)(?=[,\s\]\}]|$)/gi,  // booleans and null
                    /(?:^\s*|:\s*)(-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)(?=[,\s\]\}]|$)/g  // numbers, including 1e+21
                ];
                
                patterns.forEach(pattern => {
                    let match;
                    while ((match = pattern.exec(line)) !== null) {
                        const value = match[1];
                        if (value.toLowerCase().includes(searchQuery)) {
                            matches.push({
                                lineNumber: lineNumber,
                                type: 'value',
                                value: value,
                                column: match.index + match[0].indexOf(value)
                            });
                        }
                    }
                });
            }
        });

        if (keyFilter) {
            const lineKeys = this.buildLineKeys(data);
            return matches.filter(match => {
                const key = lineKeys[match.lineNumber];
                return key !== undefined && keyFilter.has(key.toLowerCase());
            });
        }
        return matches;
    }

    findMatches(data, query, searchType, path = '') {
        const matches = [];
        const searchQuery = query.toLowerCase();

        const traverse = (obj, currentPath) => {
            if (obj === null || typeof obj === 'undefined') return;

            if (Array.isArray(obj)) {
                obj.forEach((item, index) => {
                    traverse(item, `${currentPath}[${index}]`);
                });
            } else if (typeof obj === 'object') {
                Object.keys(obj).forEach(key => {
                    const newPath = currentPath ? `${currentPath}.${key}` : key;

                    // Check key match
                    if ((searchType === 'key' || searchType === 'both') && key.toLowerCase().includes(searchQuery)) {
                        matches.push({ path: newPath, type: 'key', value: key });
                    }

                    traverse(obj[key], newPath);
                });
            } else {
                // Check value match
                const valueStr = String(obj).toLowerCase();
                if ((searchType === 'value' || searchType === 'both') && valueStr.includes(searchQuery)) {
                    matches.push({ path: currentPath, type: 'value', value: obj });
                }
            }
        };

        traverse(data, '');
        return matches;
    }

    clearSearchHighlights() {
        this.currentSearchQuery = null;
        this.currentSearchType = null;
        this.searchResults = [];
        this.currentSearchIndex = -1;
        
        // Re-render to remove highlights
        this.updateActiveTabView();
    }

    updateSearchResults(total, current) {
        document.getElementById('searchResults').textContent = `${current}/${total}`;
    }

    previousSearchResult() {
        if (this.searchResults.length === 0) return;
        this.currentSearchIndex = (this.currentSearchIndex - 1 + this.searchResults.length) % this.searchResults.length;
        this.scrollToSearchResult(this.currentSearchIndex);
        this.updateSearchResults(this.searchResults.length, this.currentSearchIndex + 1);
    }

    nextSearchResult() {
        if (this.searchResults.length === 0) return;
        this.currentSearchIndex = (this.currentSearchIndex + 1) % this.searchResults.length;
        console.log(`Navigating to result ${this.currentSearchIndex + 1}/${this.searchResults.length}, line ${this.searchResults[this.currentSearchIndex].lineNumber}`);
        this.scrollToSearchResult(this.currentSearchIndex);
        this.updateSearchResults(this.searchResults.length, this.currentSearchIndex + 1);
    }

    scrollToSearchResult(index) {
        if (!this.searchResults || index >= this.searchResults.length) return;
        
        const result = this.searchResults[index];
        const lineNumber = result.lineNumber;
        
        // Expand any collapsed regions that contain this result
        const opened = this.expandToShowLine(lineNumber);
        
        // Update the regions it opened in the DOM without full re-render
        opened.forEach(region => this.updateCollapsedRegion(region.startLine, region));

        // Use setTimeout to ensure DOM updates are complete
        setTimeout(() => {
            // Check if we're in virtual scroll mode
            const viewer = document.querySelector('.json-viewer.virtual-scroll');
            if (viewer) {
                // For virtual scrolling, calculate the scroll position
                const computedStyle = getComputedStyle(document.documentElement);
                const fontSize = parseFloat(computedStyle.getPropertyValue('--font-size')) || 14;
                const lineHeightRatio = parseFloat(computedStyle.getPropertyValue('--line-height')) || 1.4;
                const LINE_HEIGHT = Math.ceil(fontSize * lineHeightRatio);
                
                // Calculate target scroll position (center the line in viewport)
                const row = this.virtualView ? this.virtualView.rowOfLine(lineNumber) : lineNumber - 1;
                const targetScrollTop = row * LINE_HEIGHT - (viewer.clientHeight / 2) + (LINE_HEIGHT / 2);
                viewer.scrollTop = Math.max(0, targetScrollTop);
                
                // Wait for virtual scroll to render the line
                setTimeout(() => {
                    const lineElement = document.querySelector(`.json-line[data-line="${lineNumber}"]`);
                    if (!lineElement) {
                        console.error(`Could not find line element for line ${lineNumber} after virtual scroll`);
                        return;
                    }
                    this.highlightCurrentSearchResult(lineElement, index);
                }, 100);
            } else {
                // Normal scrolling for non-virtual scroll
                const lineElement = document.querySelector(`.json-line[data-line="${lineNumber}"]`);
                if (!lineElement) {
                    console.error(`Could not find line element for line ${lineNumber}`);
                    return;
                }
                
                // Scroll to the line
                lineElement.scrollIntoView({ behavior: 'smooth', block: 'center' });
                this.highlightCurrentSearchResult(lineElement, index);
            }
        }, 50);
    }
    
    highlightCurrentSearchResult(lineElement, index) {
        // Remove all current highlights
        document.querySelectorAll('.search-highlight.current').forEach(el => {
            el.classList.remove('current');
        });
        
        // Find and highlight the current match within the line
        const highlights = lineElement.querySelectorAll('.search-highlight');
        const currentResult = this.searchResults[index];
        const lineNumber = parseInt(lineElement.getAttribute('data-line'));
        
        if (highlights.length > 0) {
            // Get all results on this line
            const lineResults = this.searchResults.filter(r => r.lineNumber === lineNumber);
            
            // Find which result on this line corresponds to our current global index
            let targetResultOnLine = null;
            for (let i = 0; i < lineResults.length; i++) {
                if (this.searchResults.indexOf(lineResults[i]) === index) {
                    targetResultOnLine = i;
                    break;
                }
            }
            
            console.log(`Line ${lineNumber}: ${highlights.length} highlights, ${lineResults.length} results, targeting result #${targetResultOnLine}`);
            
            // Apply the current class to the appropriate highlight
            if (targetResultOnLine !== null && highlights[targetResultOnLine]) {
                highlights[targetResultOnLine].classList.add('current');
            } else {
                // Fallback to first highlight
                highlights[0].classList.add('current');
            }
        }
    }
    
    expandToShowLine(targetLine) {
        // Expand any collapsed regions that contain this line, and return them
        const opened = [];
        Object.keys(this.collapsibleRegions).forEach(startLine => {
            const region = this.collapsibleRegions[startLine];
            if (region.collapsed && 
                targetLine > parseInt(startLine) && 
                targetLine <= region.endLine) {
                region.collapsed = false;
                opened.push(region);
            }
        });
        return opened;
    }



    // Our other apps: a quiet row on the start screen, and the same list
    // behind "More apps" in the status bar
    bindMoreApps() {
        const popup = document.getElementById('moreAppsPopup');
        const button = document.getElementById('moreAppsBtn');
        const setOpen = this.setMoreAppsOpen = (open) => {
            popup.hidden = !open;
            button.setAttribute('aria-expanded', String(open));
        };
        button.addEventListener('click', () => setOpen(popup.hidden));
        document.addEventListener('click', (e) => {
            if (!popup.hidden && !popup.contains(e.target) && e.target !== button) setOpen(false);
        });
        document.addEventListener('keydown', (e) => {
            if (e.key === 'Escape' && !popup.hidden) {
                setOpen(false);
                button.focus();
            }
        });

        const show = (value) => {
            const list = value?.apps?.length ? value : null;
            if (!list) setOpen(false);
            button.hidden = !list;
            document.getElementById('moreAppsStart').hidden = !list;
            for (const place of ['Start', 'Popup']) {
                document.getElementById(`moreApps${place}Title`).textContent = list ? list.title : '';
                document.getElementById(`moreApps${place}List`)
                    .replaceChildren(...(list ? list.apps.map((app) => this.moreAppLink(app)) : []));
            }
        };
        window.nativeAPI.onMoreApps((event, list) => show(list));
        window.nativeAPI.moreApps().then(show);
    }

    // Built from text and an embedded image only, never from markup in the list
    moreAppLink(app) {
        const link = document.createElement('button');
        link.type = 'button';
        link.className = 'more-app';
        const icon = document.createElement('img');
        icon.src = `data:image/png;base64,${app.icon}`;
        icon.alt = '';
        const name = document.createElement('strong');
        name.textContent = app.name;
        const description = document.createElement('span');
        description.textContent = app.description;
        const text = document.createElement('span');
        text.append(name, description);
        link.append(icon, text);
        link.addEventListener('click', () => window.nativeAPI.openMoreApp(app.id));
        return link;
    }

    showWelcome() {
        document.getElementById('welcome').style.display = 'flex';
        document.getElementById('tabContent').style.display = 'none';
    }

    hideWelcome() {
        document.getElementById('welcome').style.display = 'none';
        document.getElementById('tabContent').style.display = 'block';
    }

    toggleSettings() {
        const settingsOverlay = document.getElementById('settingsOverlay');
        if (settingsOverlay.classList.contains('active')) {
            this.hideSettings();
        } else {
            this.showSettings();
        }
    }

    showSettings() {
        this.updateSettingsUI();
        document.getElementById('settingsOverlay').classList.add('active');
    }

    hideSettings() {
        document.getElementById('settingsOverlay').classList.remove('active');
    }

    updateSettingsUI() {
        document.getElementById('themeSelect').value = this.settings.theme;
        document.getElementById('fontFamilySelect').value = this.settings.fontFamily;
        document.getElementById('settingsFontSize').value = this.settings.fontSize;
        document.getElementById('settingsFontSizeValue').textContent = this.settings.fontSize + 'px';

        // Update color inputs
        Object.keys(this.settings.colors).forEach(colorType => {
            const colorInput = document.getElementById(colorType + 'Color');
            if (colorInput) {
                colorInput.value = this.settings.colors[colorType];
            }
        });

        // Update behavior checkboxes
        document.getElementById('autoExpand').checked = this.settings.behavior.autoExpand;
        document.getElementById('showDataTypes').checked = this.settings.behavior.showDataTypes;
        document.getElementById('highlightMatches').checked = this.settings.behavior.highlightMatches;
        document.getElementById('rainbowBrackets').checked = this.settings.behavior.rainbowBrackets;
        document.getElementById('showWhitespace').checked = this.settings.behavior.showWhitespace;
        document.getElementById('showStatsBar').checked = this.settings.behavior.showStatsBar;
        document.getElementById('showPathDisplay').checked = this.settings.behavior.showPathDisplay;

        // Sync settings panel checkboxes
        const settingsArrayIndices = document.getElementById('showArrayIndices');
        if (settingsArrayIndices) settingsArrayIndices.checked = this.settings.behavior.showArrayIndices;

        const settingsStringLength = document.getElementById('showStringLength');
        if (settingsStringLength) settingsStringLength.checked = this.settings.behavior.showStringLength;

        // Update character count threshold
        const thresholdSlider = document.getElementById('stringLengthThreshold');
        const thresholdValue = document.getElementById('stringLengthThresholdValue');
        if (thresholdSlider) thresholdSlider.value = this.settings.behavior.stringLengthThreshold || 20;
        if (thresholdValue) thresholdValue.textContent = (this.settings.behavior.stringLengthThreshold || 20) + ' chars';

        // Sync settings panel rainbow brackets
        const settingsRainbowBrackets = document.querySelector('.settings-panel #rainbowBrackets');
        if (settingsRainbowBrackets) settingsRainbowBrackets.checked = this.settings.behavior.rainbowBrackets;
    }

    async saveSettings() {
        if (window.nativeAPI) {
            await window.nativeAPI.saveSettings(this.settings);
        } else {
            localStorage.setItem('jsonViewerSettings', JSON.stringify(this.settings));
        }
        this.hideSettings();
    }

    async loadSettings() {
        try {
            let settings = null;

            if (window.nativeAPI) {
                const result = await window.nativeAPI.loadSettings();
                if (result.success && result.settings) {
                    settings = result.settings;
                }
            } else {
                const stored = localStorage.getItem('jsonViewerSettings');
                if (stored) {
                    settings = JSON.parse(stored);
                }
            }

            if (settings) {
                // Deep merge to preserve nested behavior settings
                this.settings = {
                    ...this.getDefaultSettings(),
                    ...settings,
                    behavior: {
                        ...this.getDefaultSettings().behavior,
                        ...settings.behavior
                    }
                };
            }
        } catch (error) {
        }
    }

    resetSettings() {
        this.settings = this.getDefaultSettings();
        this.applySettings();
        this.updateSettingsUI();
    }

    applySettings() {
        this.applyTheme();
        this.applyFontSettings();
        this.applyColorSettings();
        this.applyBehaviorSettings();
        this.updateUI();
    }
    
    applyBehaviorSettings() {
        // Apply whitespace visibility
        document.body.classList.toggle('show-whitespace', this.settings.behavior.showWhitespace);
        
        // Apply line numbers visibility
        document.body.classList.toggle('show-line-numbers', this.settings.behavior.showLineNumbers);
        
        // Apply word wrap
        const viewers = document.querySelectorAll('.json-viewer');
        viewers.forEach(viewer => {
            viewer.classList.toggle('with-line-numbers', this.settings.behavior.showLineNumbers);
        });
    }

    applyTheme() {
        document.body.setAttribute('data-theme', this.settings.theme);
    }

    applyFontSettings() {
        document.documentElement.style.setProperty('--font-family', this.settings.fontFamily);
        document.documentElement.style.setProperty('--font-size', this.settings.fontSize + 'px');

        // Update quick controls
        document.getElementById('fontSizeRange').value = this.settings.fontSize;
        document.getElementById('fontSizeValue').textContent = this.settings.fontSize + 'px';
    }

    applyColorSettings() {
        Object.keys(this.settings.colors).forEach(colorType => {
            document.documentElement.style.setProperty(`--json-${colorType}`, this.settings.colors[colorType]);
        });
    }

    updateUI() {
        // Update behavior-related UI elements
        document.getElementById('showLineNumbers').checked = this.settings.behavior.showLineNumbers;
        document.getElementById('rainbowBrackets').checked = this.settings.behavior.rainbowBrackets;
        document.getElementById('showStatsBar').checked = this.settings.behavior.showStatsBar;
        document.getElementById('showPathDisplay').checked = this.settings.behavior.showPathDisplay;

        this.updateStatusBar();
        this.updateActiveTabView();
    }

    updateActiveTabView() {
        if (this.activeTabId) {
            this.updateContentUI();
        }
    }


    updateActiveTabViewPreservingState() {
        if (this.activeTabId) {
            // Save current scroll position
            const viewer = document.querySelector('.json-viewer');
            const scrollTop = viewer ? viewer.scrollTop : 0;
            const scrollLeft = viewer ? viewer.scrollLeft : 0;
            
            // Temporarily disable smooth scrolling
            viewer.style.scrollBehavior = 'auto';
            
            // Update the content
            this.updateContentUI();
            
            // Force immediate scroll restoration
            const updatedViewer = document.querySelector('.json-viewer');
            if (updatedViewer) {
                updatedViewer.scrollTop = scrollTop;
                updatedViewer.scrollLeft = scrollLeft;
                
                // Re-enable smooth scrolling after a moment
                setTimeout(() => {
                    updatedViewer.style.scrollBehavior = '';
                }, 100);
            }
        }
    }

    createEncodingWarning(currentEncoding) {
        const activeTab = this.tabs.find(tab => tab.id === this.activeTabId);
        if (!activeTab || !activeTab.filePath) return null;
        
        const warningDiv = document.createElement('div');
        warningDiv.className = 'encoding-warning';
        warningDiv.innerHTML = `
            <span class="warning-icon">⚠️</span>
            <span class="warning-text">This file may contain special characters. Current encoding: ${currentEncoding}</span>
            <button class="reload-encoding-btn" data-encoding="latin1">Try Latin-1</button>
            <button class="reload-encoding-btn" data-encoding="cp1252">Try Windows-1252</button>
            <button class="reload-encoding-btn" data-encoding="utf-8">Try UTF-8</button>
            <button class="close-warning-btn">×</button>
        `;
        
        // Add event listeners
        warningDiv.querySelectorAll('.reload-encoding-btn').forEach(btn => {
            btn.addEventListener('click', () => {
                const encoding = btn.dataset.encoding;
                this.reloadWithEncoding(activeTab, encoding);
                warningDiv.remove();
            });
        });
        
        warningDiv.querySelector('.close-warning-btn').addEventListener('click', () => {
            warningDiv.remove();
            // Also clear the encoding issue flag
            activeTab.hasEncodingIssues = false;
            this.updateContentUI();
        });
        
        return warningDiv;
    }

    showEncodingWarning(currentEncoding) {
        const activeTab = this.tabs.find(tab => tab.id === this.activeTabId);
        if (!activeTab || !activeTab.filePath) {
            return;
        }
        
        // Just trigger a re-render since updateContentUI now handles the warning
        this.updateContentUI();
    }

    // Re-reads the tab's file in another encoding. The user may switch tabs
    // while that runs, so it always updates the tab it was asked for.
    async reloadWithEncoding(tab, encoding) {
        if (!window.nativeAPI) return;

        try {
            const before = tab.content;
            const result = await window.nativeAPI.reloadWithEncoding({ filePath: tab.filePath, encoding });
            if (!result.success) {
                alert(`Failed to reload with ${encoding} encoding: ${result.error}`);
                return;
            }
            // The tab may have been closed or edited in the meantime
            if (!this.tabs.includes(tab)) return;
            // Edited, and maybe saved, during the read: the file may have
            // changed too, so read it again
            if (tab.content !== before) return this.reloadWithEncoding(tab, encoding);
            if (tab.dirty && !(await confirm(`Reloading "${tab.baseTitle}" discards its unsaved changes. Reload anyway?`))) return;

            // Set before loading, so the first render shows the right banner
            const previous = { encoding: tab.encoding, hasEncodingIssues: tab.hasEncodingIssues, wasAutoDetected: tab.wasAutoDetected };
            tab.encoding = encoding;
            tab.wasAutoDetected = false; // Manual selection
            // Replacement characters mean this encoding doesn't fit either
            tab.hasEncodingIssues = result.content.includes('�');
            if (!(await this.loadJsonContent(result.content, result.fileName, tab))) {
                Object.assign(tab, previous);
                return;
            }

            if (tab.id === this.activeTabId && !tab.hasEncodingIssues) {
                this.showEncodingSuccess(encoding);
            }
        } catch (error) {
            alert(`Error reloading file: ${error.message}`);
        }
    }

    createEncodingSuccess(encoding) {
        const activeTab = this.tabs.find(tab => tab.id === this.activeTabId);
        if (!activeTab || !activeTab.filePath) return null;
        
        const successDiv = document.createElement('div');
        successDiv.className = 'encoding-success';
        successDiv.innerHTML = `
            <span class="success-icon">✓</span>
            <span class="success-text">Auto-detected ${encoding} encoding. File loaded successfully.</span>
            <button class="reload-encoding-btn" data-encoding="utf-8">Try UTF-8</button>
            <button class="reload-encoding-btn" data-encoding="latin1">Try Latin-1</button>
            <button class="reload-encoding-btn" data-encoding="windows-1252">Try Windows-1252</button>
            <button class="close-warning-btn">×</button>
        `;
        
        // Add event listeners
        successDiv.querySelectorAll('.reload-encoding-btn').forEach(btn => {
            btn.addEventListener('click', () => {
                const newEncoding = btn.dataset.encoding;
                this.reloadWithEncoding(activeTab, newEncoding);
                successDiv.remove();
            });
        });
        
        successDiv.querySelector('.close-warning-btn').addEventListener('click', () => {
            successDiv.remove();
        });
        
        return successDiv;
    }

    showEncodingSuccess(encoding) {
        // Remove any existing encoding messages
        const existingWarning = document.querySelector('.encoding-warning');
        if (existingWarning) {
            existingWarning.remove();
        }
        const existingSuccess = document.querySelector('.encoding-success');
        if (existingSuccess) {
            existingSuccess.remove();
        }
        
        const successDiv = document.createElement('div');
        successDiv.className = 'encoding-success';
        successDiv.innerHTML = `
            <span class="success-icon">✓</span>
            <span class="success-text">Successfully reloaded with ${encoding} encoding</span>
        `;
        
        // Find the active tab content div
        const tabContent = document.querySelector('.tab-content.active');
        if (tabContent) {
            // Insert success message at the beginning of the tab content
            tabContent.insertBefore(successDiv, tabContent.firstChild);
            
            // Auto-remove after 3 seconds
            setTimeout(() => {
                successDiv.remove();
            }, 3000);
        }
    }
}

// Initialize the application
const app = new JSONViewer();

// Make app globally accessible for onclick handlers
window.app = app;
