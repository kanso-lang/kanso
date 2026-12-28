/* The landing page's samples are the real thing: edit them, run them, and the
   toolchain that answers is the one in your tab. The engine is a megabyte, so
   nothing loads until you touch a chip, button, or editor — a visitor who only
   reads still gets a static page. */
'use strict';
(function () {
  /* ---------- quickstart shell / agent tabs ---------- */
  const qsPanel = document.getElementById('qs-panel');
  if (qsPanel) {
    const tabs = [...qsPanel.querySelectorAll('[data-qs-tab]')];
    const shellPane = document.getElementById('qs-shell');
    const agentPane = document.getElementById('qs-agent');
    const copyButton = document.getElementById('qs-copy');
    const panes = { shell: shellPane, agent: agentPane };
    const copyText = {
      shell: [
        'git clone https://github.com/kanso-lang/kanso',
        'cd kanso',
        'cargo build --release',
        './target/release/kanso run examples/hello.kso',
      ].join('\n'),
      agent: agentPane
        ? agentPane.textContent.replace(/\s+/g, ' ').trim()
        : '',
    };
    let activeTab = 'shell';
    let copyTimer = null;

    const selectTab = (name) => {
      activeTab = name;
      tabs.forEach((tab) => {
        const on = tab.dataset.qsTab === name;
        tab.setAttribute('aria-selected', on ? 'true' : 'false');
      });
      Object.keys(panes).forEach((key) => {
        if (panes[key]) panes[key].hidden = key !== name;
      });
    };

    tabs.forEach((tab) => {
      tab.addEventListener('click', () => selectTab(tab.dataset.qsTab));
    });

    const writeClipboard = async (text) => {
      if (navigator.clipboard && navigator.clipboard.writeText) {
        await navigator.clipboard.writeText(text);
        return;
      }
      const scratch = document.createElement('textarea');
      scratch.value = text;
      scratch.setAttribute('readonly', '');
      scratch.style.position = 'fixed';
      scratch.style.opacity = '0';
      document.body.appendChild(scratch);
      scratch.select();
      document.execCommand('copy');
      scratch.remove();
    };

    if (copyButton) {
      copyButton.addEventListener('click', async () => {
        try {
          await writeClipboard(copyText[activeTab] || '');
          copyButton.textContent = 'copied';
          if (copyTimer) clearTimeout(copyTimer);
          copyTimer = setTimeout(() => {
            copyButton.textContent = 'copy';
          }, 1600);
        } catch (e) {
          copyButton.textContent = 'copy failed';
          if (copyTimer) clearTimeout(copyTimer);
          copyTimer = setTimeout(() => {
            copyButton.textContent = 'copy';
          }, 1600);
        }
      });
    }
  }

  /* ---------- browser engine wiring ---------- */
  const engine = window.KansoEngine;
  if (!engine) return;
  const { ready, playSource, runLibrary, highlight } = engine;

  let woken = false;
  let engineReady = false;
  let wakePromise = null;
  const pendingButtons = new Set();

  const wake = (button) => {
    if (engineReady) return wakePromise;
    if (button) {
      pendingButtons.add(button);
      if (button.textContent === 'run') {
        button.textContent = 'waking the engine…';
      }
    }
    if (!woken) {
      woken = true;
      wakePromise = ready().then(() => {
        engineReady = true;
        pendingButtons.forEach((btn) => {
          btn.textContent = 'run';
          btn.disabled = false;
        });
        pendingButtons.clear();
      });
    }
    return wakePromise;
  };

  const fitBox = (box, value, minLines) => {
    const trimmed = value.replace(/\n$/, '');
    const lines = Math.max(minLines, trimmed ? trimmed.split('\n').length : 1);
    box.style.height = `calc(${lines} * 1.7 * 0.875rem + 2.2rem)`;
  };

  /* ---------- hero panel + preset chips ---------- */
  const panel = document.getElementById('hero-play');
  if (panel) {
    const editor = document.getElementById('hero-editor');
    const editBox = editor.parentElement;
    const mirror = document.getElementById('hero-mirror');
    const output = document.getElementById('hero-output');
    const runButton = document.getElementById('hero-run');
    const titleBar = panel.querySelector('.code-panel-title');
    const titleNode = titleBar ? titleBar.firstChild : null;

    const defaultSource = editor.value;
    const defaultTitle = titleNode ? titleNode.textContent.trim() : 'examples/pipes.kso';

    const PRESETS = [
      {
        id: 'pipes',
        label: 'pipes',
        title: defaultTitle,
        source: defaultSource,
      },
      {
        id: 'canonical',
        label: 'canonical form',
        title: 'canonical_form.kso',
        source: [
          '# Two spaces before `=` is a syntax error.',
          'x  = 1',
          'print x',
          '',
        ].join('\n'),
      },
      {
        id: 'divzero',
        label: 'divide by zero',
        title: 'divide_by_zero.kso',
        source: [
          'fn show f:divide_by_zero',
          '  "handled: {f}"',
          '',
          'fn show n',
          '  "result: {n}"',
          '',
          'b = 0',
          '10 / b . show . print',
          '',
        ].join('\n'),
      },
      {
        id: 'fact50',
        label: '50!',
        title: 'factorial_50.kso',
        source: [
          'fn fact 0',
          '  1',
          '',
          'fn fact n',
          '  n * fact (n - 1)',
          '',
          'print "50! = {fact 50}"',
          '',
        ].join('\n'),
      },
    ];

    /* the <pre> is the scroll container; the <code> mirror inside it is inline
       and cannot scroll, so the highlight layer has to be moved by its parent
       or it lags behind the textarea and reads as a ghost copy */
    const mirrorScroll = mirror.parentElement;
    const track = () => {
      mirrorScroll.scrollTop = editor.scrollTop;
      mirrorScroll.scrollLeft = editor.scrollLeft;
    };
    const paint = () => {
      mirror.innerHTML = highlight(editor.value) + '\n';
      fitBox(editBox, editor.value, 4);
      track();
    };

    const run = async () => {
      wake(runButton);
      output.textContent = 'running…';
      output.classList.remove('play-error');
      const source = editor.value.replace(/\n*$/, '\n');
      const result = await playSource(source);
      output.textContent = result.text || '(no output)';
      output.classList.toggle('play-error', result.code !== 0);
      panel.classList.add('has-run');
    };

    const presetBar = document.createElement('div');
    presetBar.className = 'hero-presets';
    presetBar.setAttribute('role', 'group');
    presetBar.setAttribute('aria-label', 'example presets');

    const chips = PRESETS.map((preset, index) => {
      const chip = document.createElement('button');
      chip.type = 'button';
      chip.className = 'hero-chip';
      chip.textContent = preset.label;
      chip.setAttribute('aria-pressed', index === 0 ? 'true' : 'false');
      chip.addEventListener('click', () => {
        chips.forEach((other) => other.setAttribute('aria-pressed', 'false'));
        chip.setAttribute('aria-pressed', 'true');
        if (titleNode && titleNode.nodeType === Node.TEXT_NODE) {
          titleNode.textContent = `\n        ${preset.title}\n        `;
        }
        editor.value = preset.source;
        paint();
        run();
      });
      presetBar.appendChild(chip);
      return chip;
    });

    if (titleBar) {
      titleBar.insertAdjacentElement('afterend', presetBar);
    }

    editor.addEventListener('input', () => {
      paint();
      wake(runButton);
    });
    editor.addEventListener('scroll', track);
    editor.addEventListener('focus', () => wake(runButton), { once: true });
    editor.addEventListener('keydown', (event) => {
      if ((event.metaKey || event.ctrlKey) && event.key === 'Enter') {
        event.preventDefault();
        run();
      }
      if (event.key === 'Tab') {
        event.preventDefault();
        const at = editor.selectionStart;
        editor.setRangeText('  ', at, editor.selectionEnd, 'end');
        paint();
      }
    });
    runButton.addEventListener('click', run);

    // carry whatever the visitor typed into the full playground
    const openLink = document.getElementById('hero-open');
    if (openLink) {
      openLink.addEventListener('click', () => {
        try {
          sessionStorage.setItem('kanso-carry', editor.value);
        } catch (e) {
          /* private mode: the playground just opens on its own example */
        }
      });
    }

    paint();
  }

  /* ---------- live showcase panels in #programs ---------- */
  /* Same capability checks as book-play.js: only upgrade panels whose source
     can actually execute inside the browser tab. */
  const NEEDS_A_MACHINE = /\b(?:os\/(?:read_file|write_file|args|list_dir|run|make_dir|exists|is_dir|modified|read_bytes)|io\/(?:stdin|read_line)|fiber\/(?:contain)|debug\/(?:see))\b/;

  const localImport = (src) =>
    src.split('\n').some((line) => {
      const bare = line.trimStart();
      return bare.startsWith('import ') && !bare.startsWith('import "std/');
    });

  const runnable = (src) => !NEEDS_A_MACHINE.test(src) && !localImport(src);

  const exportsPlay = (src) => src.startsWith('pub play') || src.includes('\npub play');

  function sampleOf(codePanel) {
    const title = codePanel.querySelector('.code-panel-title');
    const code = codePanel.querySelector(':scope > pre > code');
    if (!title || !code) return null;
    const name = title.textContent.trim();
    if (!name.endsWith('.kso')) return null;
    const source = code.textContent.replace(/\n*$/, '\n');
    return { name, stem: name.slice(0, -4), source, title, code };
  }

  function upgradeProgramPanel(codePanel) {
    const sample = sampleOf(codePanel);
    if (!sample || !runnable(sample.source)) return;

    const actions = document.createElement('span');
    actions.className = 'panel-actions';

    const resetButton = document.createElement('button');
    resetButton.type = 'button';
    resetButton.className = 'panel-reset';
    resetButton.textContent = 'reset';
    resetButton.disabled = true;

    const runButton = document.createElement('button');
    runButton.type = 'button';
    runButton.className = 'panel-run';
    runButton.textContent = 'run';

    actions.appendChild(resetButton);
    actions.appendChild(runButton);
    sample.title.classList.add('has-controls');
    sample.title.appendChild(actions);

    const edit = document.createElement('div');
    edit.className = 'panel-edit';
    const mirrorScroll = document.createElement('pre');
    mirrorScroll.setAttribute('aria-hidden', 'true');
    const mirror = document.createElement('code');
    mirrorScroll.appendChild(mirror);
    const editor = document.createElement('textarea');
    editor.spellcheck = false;
    editor.autocomplete = 'off';
    editor.setAttribute('aria-label', `editable ${sample.name}`);
    editor.value = sample.source;
    edit.appendChild(mirrorScroll);
    edit.appendChild(editor);
    sample.code.parentElement.replaceWith(edit);

    const track = () => {
      mirrorScroll.scrollTop = editor.scrollTop;
      mirrorScroll.scrollLeft = editor.scrollLeft;
    };
    const paint = () => {
      mirror.innerHTML = highlight(editor.value) + '\n';
      fitBox(edit, editor.value, 3);
      track();
    };
    paint();

    const output = codePanel.querySelector('.code-output pre code');
    const recorded = output ? output.innerHTML : '';

    const syncReset = () => {
      const changed = editor.value !== sample.source || codePanel.classList.contains('panel-ran');
      resetButton.disabled = !changed;
    };

    const run = async () => {
      wake(runButton);
      runButton.disabled = true;
      if (output) {
        output.textContent = 'running…';
        output.classList.remove('play-error');
      }
      const source = editor.value.replace(/\n*$/, '\n');
      const answer = exportsPlay(source)
        ? await runLibrary(sample.stem, source)
        : await playSource(source);
      runButton.disabled = false;
      if (output) {
        output.textContent = answer.text === '' ? '(no output)' : answer.text;
        output.classList.toggle('play-error', answer.code !== 0);
      }
      codePanel.classList.add('panel-ran');
      syncReset();
    };

    const reset = () => {
      editor.value = sample.source;
      paint();
      if (output) {
        output.innerHTML = recorded;
        output.classList.remove('play-error');
      }
      codePanel.classList.remove('panel-ran');
      syncReset();
    };

    runButton.addEventListener('click', run);
    resetButton.addEventListener('click', reset);
    editor.addEventListener('input', () => {
      paint();
      syncReset();
      wake(runButton);
    });
    editor.addEventListener('scroll', track);
    editor.addEventListener('focus', () => wake(runButton), { once: true });
    editor.addEventListener('keydown', (event) => {
      if ((event.metaKey || event.ctrlKey) && event.key === 'Enter') {
        event.preventDefault();
        run();
      }
      if (event.key === 'Tab') {
        event.preventDefault();
        const at = editor.selectionStart;
        editor.setRangeText('  ', at, editor.selectionEnd, 'end');
        paint();
        syncReset();
      }
    });
  }

  const programsSection = document.getElementById('programs');
  if (programsSection) {
    programsSection.querySelectorAll('.code-panel').forEach(upgradeProgramPanel);
  }
})();
