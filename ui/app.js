(() => {
  'use strict';

  /* 小窗（quick.html）与主界面（index.html）共用本脚本 */
  const QUICK = document.documentElement.dataset.window === 'quick';
  const ROOT = QUICK ? '#quick' : '#app';

  /* ---------------- Tauri 桥接（在浏览器里直接打开本页面时退化为预览桩） ---------------- */
  const tauri = window.__TAURI__;
  const previewHandlers = {};
  const PREVIEW = {
    version: 'preview',
    autoRule: '自动：非中文→中文 / 中文→英文',
    systemTheme: 'dark',
    config: {
      api: { provider: 'deepseek', baseUrl: 'https://api.deepseek.com', apiKey: '', model: 'deepseek-flash', temperature: 0.3, format: 'chat' },
      general: {
        theme: 'system', autoHide: false, alwaysOnTop: false, autoStart: false, startHidden: false,
        autoTranslate: true, showDiff: true, wordDetail: true, autoSwitchModel: true, contextMenu: true, fontSize: 15, sourceLang: 'auto', targetLang: 'auto',
        lastMode: 'translate', lastStyle: 'general',
      },
      models: [
        { id: 'm1', name: 'DeepSeek 日常', api: { provider: 'deepseek', baseUrl: 'https://api.deepseek.com', apiKey: '', model: 'deepseek-flash', temperature: 0.3, format: 'chat' } },
        { id: 'm2', name: 'Qwen MT 翻译', api: { provider: 'qwen-mt', baseUrl: 'https://dashscope.aliyuncs.com/compatible-mode/v1', apiKey: '', model: 'qwen-mt-flash', temperature: 0.3, format: 'qwen-mt' } },
      ],
      activeModel: 'm1',
    },
    builtinStyles: [
      { id: 'general', name: '通用', icon: '✨', description: '准确、自然、流畅', translatePrompt: '', polishPrompt: '', builtin: true },
      { id: 'letter', name: '书信', icon: '✉️', description: '正式书信', translatePrompt: '', polishPrompt: '', builtin: true },
      { id: 'paper', name: '科研论文', icon: '🎓', description: '学术论文', translatePrompt: '', polishPrompt: '', builtin: true },
      { id: '3gpp', name: '3GPP 提案', icon: '📡', description: '3GPP 贡献文稿', translatePrompt: '', polishPrompt: '', builtin: true },
    ],
    langs: [
      { code: 'auto', name: '自动检测' }, { code: 'zh', name: '中文（简体）' }, { code: 'en', name: 'English' },
      { code: 'ja', name: '日本語' }, { code: 'fr', name: 'Français' },
    ],
    history: [
      {
        id: 'p1',
        time: Math.floor(Date.now() / 1000) - 300,
        mode: 'polish',
        styleId: 'paper',
        styleName: '科研论文',
        sourceLang: 'auto',
        targetLang: 'auto',
        source: 'The results is very good and show a lot of improvement.',
        result: 'The results are excellent and demonstrate substantial improvement.（润色 · 科研论文）',
      },
    ],
  };
  PREVIEW.defaultShortcuts = { wake: 'DoubleCtrl+C', show: 'Ctrl+Shift+D', replace: 'Ctrl+Enter', rerun: 'Ctrl+Shift+Enter', toggleMode: 'Ctrl+Tab', copy: 'Ctrl+Shift+C', history: 'Ctrl+H', settings: 'Ctrl+,', hide: 'Esc' };
  PREVIEW.config.shortcuts = { ...PREVIEW.defaultShortcuts };
  PREVIEW.config.styles = PREVIEW.builtinStyles.map((s) => ({ ...s }));
  const previewInvoke = async (cmd, args) => {
    if (cmd === 'bootstrap') return PREVIEW;
    if (cmd === 'start_task') {
      const id = 't' + Date.now();
      const raw = args.payload.text || '';
      const t = raw.trim();
      const isWord = args.payload.mode === 'translate'
        && t.length > 0 && t.length <= 20
        && !/[\n\r。！？；，、.!?;,:：]/.test(t)
        && t.split(/\s+/).length <= 2
        && /\p{L}/u.test(t);
      if (isWord && previewHandlers['llm-meta']) previewHandlers['llm-meta']({ payload: { id, word_mode: true } });
      const prefix = args.payload.mode === 'polish' ? '【预览润色】' : '【预览翻译】';
      const reply = isWord
        ? t + '\n\n名词：① ' + t + '；② ' + t + ' 的含义二；③ ' + t + ' 的含义三\n形容词：① ' + t + ' 的；② ' + t + ' 的引申义\n例：' + t + ' here. → 在这里' + t + '。'
        : prefix + raw;
      const text = reply.split('');
      let i = 0;
      const timer = setInterval(() => {
        const piece = text.slice(i, i + 4).join('');
        i += 4;
        if (previewHandlers['llm-chunk']) previewHandlers['llm-chunk']({ payload: { id, delta: piece } });
        if (i >= text.length) {
          clearInterval(timer);
          if (previewHandlers['llm-done']) previewHandlers['llm-done']({ payload: { id, text: reply, cancelled: false, elapsed_ms: 800 } });
        }
      }, 40);
      return id;
    }
    if (cmd === 'get_history') return PREVIEW.history;
    if (cmd === 'get_system_theme') {
      return window.matchMedia && window.matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark';
    }
    if (cmd === 'default_config') {
      return {
        api: { ...PREVIEW.config.api },
        general: {
          theme: 'system', autoHide: true, alwaysOnTop: false, autoStart: false, startHidden: false,
          autoTranslate: true, showDiff: true, wordDetail: true, autoSwitchModel: true, contextMenu: true, fontSize: 15,
          sourceLang: 'auto', targetLang: 'auto', lastMode: 'translate', lastStyle: 'general',
        },
        shortcuts: { ...PREVIEW.defaultShortcuts },
        styles: PREVIEW.builtinStyles.map((s) => ({ ...s })),
      };
    }
    // 浏览器预览里没有来源窗口，模拟后端的 NO_TARGET
    if (cmd === 'replace_selection') throw 'NO_TARGET';
    return null;
  };
  const previewListen = async (name, cb) => { previewHandlers[name] = cb; return () => {}; };
  // 仅浏览器预览用：手动触发一个后端事件，便于验证界面逻辑
  if (!tauri) window.__previewEmit = (name, payload) => { const h = previewHandlers[name]; if (h) h({ payload }); };
  const invoke = tauri ? tauri.core.invoke : previewInvoke;
  const listen = tauri ? tauri.event.listen : previewListen;

  /* ---------------- 常量 ---------------- */
  const DEFAULT_SHORTCUTS = {
    wake: 'DoubleCtrl+C', show: 'Ctrl+Shift+D', replace: 'Ctrl+Enter', rerun: 'Ctrl+Shift+Enter',
    toggleMode: 'Ctrl+Tab', copy: 'Ctrl+Shift+C', history: 'Ctrl+H', settings: 'Ctrl+,', hide: 'Esc',
  };
  const SHORTCUT_DEFS = [
    { key: 'wake', label: '唤醒翻译 / 润色', desc: '在任意软件中生效，建议使用默认Ctrl+C+C组合', global: true, allowDouble: true },
    { key: 'show', label: '显示 / 聚焦主窗口', desc: '全局生效的组合键，窗口在托盘里时也能唤出', global: true },
    { key: 'replace', label: '替换原文', desc: '把结果替换回原软件中选中的文字' },
    { key: 'rerun', label: '重新生成', desc: '立即重新翻译 / 润色' },
    { key: 'toggleMode', label: '切换翻译 / 润色', desc: '在翻译和润色两种模式间切换' },
    { key: 'copy', label: '复制结果', desc: '复制结果到剪贴板' },
    { key: 'history', label: '历史记录', desc: '打开 / 关闭历史记录' },
    { key: 'settings', label: '打开设置', desc: '打开设置弹窗' },
    { key: 'hide', label: '隐藏窗口', desc: '隐藏到系统托盘' },
  ];

  const PROVIDERS = [
    { id: 'deepseek', name: 'DeepSeek', baseUrl: 'https://api.deepseek.com', model: 'deepseek-flash', models: ['deepseek-flash', 'deepseek-v4-pro'], format: 'chat' },
    { id: 'openai', name: 'OpenAI', baseUrl: 'https://api.openai.com/v1', model: 'gpt-6-luna', models: ['gpt-6-luna', 'gpt-6.2-sol', 'gpt-6.3-astra', 'gpt-6.1-terra'], format: 'chat' },
    { id: 'moonshot', name: 'Moonshot (Kimi)', baseUrl: 'https://api.moonshot.cn/v1', model: 'kimi-k3.1-pro', models: ['kimi-k3.1-pro', 'kimi-k3.1-pro-highspeed', 'kimi-k3', 'kimi-k2.6'], format: 'chat' },
    { id: 'zhipu', name: '智谱 GLM', baseUrl: 'https://open.bigmodel.cn/api/paas/v4', model: 'glm-5.3-flash', models: ['glm-5.3-flash', 'glm-5.4', 'glm-5.3-flashx'], format: 'chat' },
    { id: 'qwen', name: '通义千问', baseUrl: 'https://dashscope.aliyuncs.com/compatible-mode/v1', model: 'qwen3.7-plus', models: ['qwen3.7-plus', 'qwen4-max', 'qwen3.8-flash'], format: 'chat' },
    { id: 'qwen-mt', name: '通义千问 Qwen-MT（翻译专用）', baseUrl: 'https://dashscope.aliyuncs.com/compatible-mode/v1', model: 'qwen-mt-flash', models: ['qwen-mt-flash', 'qwen-mt-plus', 'qwen-mt-lite'], format: 'qwen-mt' },
    { id: 'minimax', name: 'MiniMax（国内）', baseUrl: 'https://api.minimax.cn/v1', model: 'MiniMax-M3.1-Flash', models: ['MiniMax-M3.1-Flash', 'MiniMax-M4', 'MiniMax-M4-Highspeed', 'MiniMax-M3'], format: 'chat' },
    { id: 'minimax-intl', name: 'MiniMax（国际）', baseUrl: 'https://api.minimax.io/v1', model: 'MiniMax-M3.1-Flash', models: ['MiniMax-M3.1-Flash', 'MiniMax-M4', 'MiniMax-M4-Highspeed', 'MiniMax-M3'], format: 'chat' },
    { id: 'siliconflow', name: 'SiliconFlow 硅基流动', baseUrl: 'https://api.siliconflow.cn/v1', model: 'deepseek-ai/DeepSeek-V3.2', models: ['deepseek-ai/DeepSeek-V3.2', 'Qwen/Qwen3.6-27B', 'Pro/moonshotai/Kimi-K2.6', 'Pro/zai-org/GLM-5.1'], format: 'chat' },
    { id: 'groq', name: 'Groq', baseUrl: 'https://api.groq.com/openai/v1', model: 'openai/gpt-oss-120b', models: ['openai/gpt-oss-120b', 'openai/gpt-oss-20b', 'qwen/qwen3.8-27b'], format: 'chat' },
    { id: 'ollama', name: 'Ollama（本地）', baseUrl: 'http://127.0.0.1:11434/v1', model: 'qwen3:4b', models: ['qwen3:4b', 'qwen3:30b', 'gemma3:4b', 'qwen2.5:7b'], format: 'chat' },
    { id: 'custom', name: '自定义（OpenAI 兼容）', baseUrl: '', model: '', models: [], format: 'chat' },
  ];

  const SVG = {
    edit: '<svg viewBox="0 0 24 24"><path d="M4 20h4l10-10-4-4L4 16v4z"/><path d="M13.5 6.5l4 4"/></svg>',
    trash: '<svg viewBox="0 0 24 24"><path d="M4 7h16M9 7V5h6v2M6 7l1 13h10l1-13"/></svg>',
    grip: '<svg viewBox="0 0 24 24"><path d="M8 6h.01M8 12h.01M8 18h.01M16 6h.01M16 12h.01M16 18h.01"/></svg>',
  };

  /* ---------------- 状态 ---------------- */
  const state = {
    config: null,
    builtinStyles: [],
    langs: [],
    history: [],
    mode: 'translate',
    styleId: 'general',
    sourceLang: 'auto',
    targetLang: 'auto',
    autoRule: '',
    loaded: null,
    wordMode: false,
    taskId: null,
    minTs: 0,
    streaming: false,
    result: '',
    resultSource: '',
    view: 'clean',
    quick: false,
    hasFocus: false,
    focusAt: 0,
    debounceTimer: null,
    persistTimer: null,
    editingStyleId: null,
    modelView: 'list',
    editingModelId: null,
    defaultShortcuts: null,
    systemTheme: 'light',
    shortcutsDraft: null,
    capturing: null,
  };

  // 小窗里的元素用 data-el 标记，与主界面同名的 id 对应
  const $ = (id) => (QUICK ? document.querySelector('#quick [data-el="' + id + '"]') : null) || document.getElementById(id);
  const el = (tag, cls, text) => {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text !== undefined) node.textContent = text;
    return node;
  };
  const cloneConfig = () => JSON.parse(JSON.stringify(state.config));

  /* ---------------- 小工具 ---------------- */
  function toast(message, ms = 2200) {
    const host = $('toast-host');
    const node = el('div', 'toast', message);
    host.appendChild(node);
    setTimeout(() => {
      node.classList.add('out');
      setTimeout(() => node.remove(), 220);
    }, ms);
  }

  function formatTime(sec) {
    const d = new Date(sec * 1000);
    const diff = Math.floor((Date.now() - d.getTime()) / 1000);
    if (diff < 60) return '刚刚';
    if (diff < 3600) return Math.floor(diff / 60) + ' 分钟前';
    const pad = (n) => String(n).padStart(2, '0');
    const today = new Date();
    if (d.toDateString() === today.toDateString()) return pad(d.getHours()) + ':' + pad(d.getMinutes());
    return (d.getMonth() + 1) + '月' + d.getDate() + '日 ' + pad(d.getHours()) + ':' + pad(d.getMinutes());
  }

  /* ---------------- 模型配置：列表 / 详情 ---------------- */
  function savedModels() {
    return (state.config && Array.isArray(state.config.models) && state.config.models) || [];
  }
  function activeModelId() {
    const list = savedModels();
    const id = state.config && state.config.activeModel;
    return list.some((m) => m.id === id) ? id : (list[0] ? list[0].id : '');
  }
  function autoModelName(api) {
    const p = PROVIDERS.find((x) => x.id === (api && api.provider));
    return (p ? p.name : '自定义') + (api && api.model ? ' · ' + api.model : '');
  }
  function modelLabel(m) {
    if (!m) return '';
    if (m.name && m.name.trim()) return m.name.trim();
    return autoModelName(m.api || {});
  }
  function modelDetail(m) {
    const api = (m && m.api) || {};
    const p = PROVIDERS.find((x) => x.id === api.provider);
    return (p ? p.name : '自定义') + ' · ' + (api.model || '未设置模型') + (api.format === 'qwen-mt' ? ' · Qwen MT' : '');
  }
  // 主界面右下角的模型选择；还没有保存任何模型时隐藏
  function renderModelPicker() {
    const sel = $('model-select');
    if (!sel) return;
    const wrap = sel.parentElement;
    const list = savedModels();
    if (!list.length) {
      sel.textContent = '';
      if (wrap) wrap.hidden = true;
      return;
    }
    if (wrap) wrap.hidden = false;
    const active = activeModelId();
    sel.textContent = '';
    for (const m of list) {
      const o = el('option', '', modelLabel(m));
      o.value = m.id;
      sel.appendChild(o);
    }
    sel.value = active;
    const cur = list.find((m) => m.id === active);
    sel.title = cur ? '当前模型：' + modelDetail(cur) + '（点击切换）' : '';
    sel.disabled = list.length <= 1;
  }
  // 设置里的模型列表：添加 / 编辑 / 删除
  function renderModelsList() {
    const host = $('models-list');
    if (!host) return;
    host.textContent = '';
    const list = savedModels();
    const active = activeModelId();
    list.forEach((m) => {
      const row = el('div', 'model-row' + (m.id === active ? ' is-active' : ''));
      const main = el('div', 'm-main');
      const name = el('div', 'm-name');
      name.appendChild(el('span', '', modelLabel(m)));
      if (m.id === active) name.appendChild(el('span', 'tag-builtin', '当前'));
      main.append(name, el('div', 'm-desc', modelDetail(m)));
      const actions = el('div', 's-actions');
      const edit = el('button', 'ghost-btn s-act', '编辑');
      edit.type = 'button';
      edit.addEventListener('click', () => openModelDetail(m.id));
      const del = el('button', 'ghost-btn s-act del', '删除');
      del.type = 'button';
      del.addEventListener('click', () => deleteModel(m.id));
      actions.append(edit, del);
      row.append(main, actions);
      host.appendChild(row);
    });
  }
  // 视图切换：没有任何已保存模型时直接显示详情页；否则显示列表
  function renderModelView() {
    const listView = $('models-list-view');
    const detail = $('model-detail');
    if (!listView || !detail) return;
    const showList = state.modelView === 'list' && savedModels().length > 0;
    listView.hidden = !showList;
    detail.hidden = showList;
    if (showList) renderModelsList();
    else {
      // 详情视图下清掉列表里的旧行，避免隐藏后仍留有上一次的内容
      const host = $('models-list');
      if (host) host.textContent = '';
    }
  }
  function openModelList() {
    if (!savedModels().length) {
      openModelDetail(null);
      return;
    }
    state.modelView = 'list';
    state.editingModelId = null;
    renderModelView();
  }
  function openModelDetail(id) {
    const hasModels = savedModels().length > 0;
    const m = id ? savedModels().find((x) => x.id === id) : null;
    state.modelView = 'detail';
    state.editingModelId = m ? m.id : null;
    fillApiForm(m ? m.api : state.config.api);
    $('cfg-model-name').value = m ? modelLabel(m) : '';
    $('model-detail-title').textContent = m
      ? '编辑模型'
      : (hasModels ? '添加模型' : '还没有保存任何模型：填写下面的配置后点击「保存模型」');
    $('model-detail-delete').hidden = !m;
    $('model-detail-cancel').hidden = !hasModels;
    $('cfg-test-result').textContent = '';
    $('cfg-test-result').className = 'test-result';
    renderModelView();
  }
  // 保存详情页里的模型：新建或更新，并设为当前模型
  async function saveModelFromForm(opts = {}) {
    const api = readApiForm();
    const name = ($('cfg-model-name').value || '').trim() || autoModelName(api);
    const cfg = cloneConfig();
    const models = savedModels().map((m) => ({ ...m, api: { ...m.api } }));
    let id = state.editingModelId;
    if (id) {
      const i = models.findIndex((m) => m.id === id);
      if (i >= 0) {
        models[i].api = { ...api };
        models[i].name = name;
      } else {
        models.push({ id, name, api: { ...api } });
      }
    } else {
      id = 'm' + Date.now().toString(36);
      models.push({ id, name, api: { ...api } });
    }
    cfg.models = models;
    cfg.activeModel = id;
    cfg.api = { ...api };
    await invoke('save_config', { config: cfg });
    state.config = cfg;
    state.editingModelId = null;
    applyAppearance();
    renderModelPicker();
    openModelList();
    if (!opts.silent) toast('模型「' + name + '」已保存');
  }
  // 主界面右下角切换模型
  async function switchModel(id) {
    const m = savedModels().find((x) => x.id === id);
    if (!m) return;
    const cfg = cloneConfig();
    cfg.api = { ...m.api };
    cfg.activeModel = id;
    try {
      await invoke('save_config', { config: cfg });
      state.config = cfg;
      applyAppearance();
      renderModelPicker();
      if (!$('settings-modal').hidden && state.modelView === 'list') renderModelsList();
      toast('已切换到「' + modelLabel(m) + '」');
    } catch (err) {
      toast('切换失败：' + err);
    }
  }
  async function deleteModel(id) {
    const remaining = savedModels().filter((m) => m.id !== id).map((m) => ({ ...m, api: { ...m.api } }));
    const cfg = cloneConfig();
    cfg.models = remaining;
    if (!remaining.length) {
      // 一个都不剩：回到详情页，表单沿用当前这套配置作为初值
      cfg.activeModel = '';
    } else if (!remaining.some((m) => m.id === cfg.activeModel)) {
      cfg.activeModel = remaining[0].id;
      cfg.api = { ...remaining[0].api };
    }
    try {
      await invoke('save_config', { config: cfg });
      state.config = cfg;
      applyAppearance();
      renderModelPicker();
      openModelList();
      toast('模型已删除');
    } catch (err) {
      toast('删除失败：' + err);
    }
  }
  // 唤醒文字：既支持纯字符串，也支持 { text, mode }（右键菜单指定了翻译 / 润色）
  function readCapture(payload) {
    if (typeof payload === 'string') return { text: payload, mode: '' };
    if (payload && typeof payload === 'object') {
      return {
        text: typeof payload.text === 'string' ? payload.text : '',
        mode: payload.mode === 'polish' || payload.mode === 'translate' ? payload.mode : '',
      };
    }
    return { text: '', mode: '' };
  }
  // 外部入口（右键菜单）指定了模式：切换并落盘，但不立刻重新生成，随后统一处理这段文字
  function applyRequestedMode(mode) {
    state.mode = mode;
    state.loaded = null;
    syncModeButtons();
    applyModeUi();
    state.config.general.lastMode = mode;
    persist();
  }

  function allStyles() {
    return (state.config && Array.isArray(state.config.styles) && state.config.styles) || [];
  }
  function currentStyle() {
    return allStyles().find((s) => s.id === state.styleId) || allStyles()[0] || { name: '通用', icon: '✨' };
  }
  function langName(code) {
    const l = state.langs.find((x) => x.code === code);
    return l ? l.name : code;
  }
  function modalOpen() {
    const settings = $('settings-modal');
    const style = $('style-modal');
    return Boolean((settings && !settings.hidden) || (style && !style.hidden));
  }
  function persist() {
    return invoke('save_config', { config: state.config }).catch((e) => console.warn('保存配置失败', e));
  }
  function persistSoon() {
    clearTimeout(state.persistTimer);
    state.persistTimer = setTimeout(persist, 400);
  }

  /* ---------------- 外观与头部 ---------------- */
  // 主题切换按钮的图标：浅色主题显示月亮，深色主题显示太阳
  const ICON_MOON = '<svg viewBox="0 0 24 24"><path d="M20 14.5A8.5 8.5 0 0 1 9.5 4a7 7 0 1 0 10.5 10.5z"/></svg>';
  const ICON_SUN = '<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/></svg>';

  // 实际生效的外观：主题设为「跟随系统」时取系统当前外观
  function effectiveTheme() {
    const t = state.config.general.theme;
    return t === 'system' ? (state.systemTheme === 'light' ? 'light' : 'dark') : t === 'light' ? 'light' : 'dark';
  }

  function applyAppearance() {
    const g = state.config.general;
    const theme = effectiveTheme();
    document.documentElement.dataset.theme = theme;
    const themeBtn = $('btn-theme');
    if (themeBtn) {
      themeBtn.innerHTML = theme === 'dark' ? ICON_SUN : ICON_MOON;
      themeBtn.title = theme === 'dark' ? '切换到浅色主题' : '切换到深色主题';
    }
    document.documentElement.style.setProperty('--fs', g.fontSize + 'px');
    const provider = PROVIDERS.find((p) => p.id === state.config.api.provider);
    const modelInfo = $('model-info');
    if (modelInfo) modelInfo.textContent = (provider ? provider.name : '自定义') + ' · ' + (state.config.api.model || '未设置模型');
    const needsKey = !state.config.api.apiKey.trim() && !/^https?:\/\/(localhost|127\.0\.0\.1)/i.test(state.config.api.baseUrl || '');
    const banner = $('api-banner');
    if (banner) banner.hidden = !needsKey;
    $('view-switch').hidden = !(shownMode() === 'polish' && g.showDiff);
  }

  function renderLangs() {
    const src = $('source-lang');
    const tgt = $('target-lang');
    src.textContent = '';
    tgt.textContent = '';
    for (const l of state.langs) {
      const o = el('option', '', l.name);
      o.value = l.code;
      src.appendChild(o);
      tgt.appendChild(o.cloneNode(true));
    }
    src.value = state.sourceLang;
    tgt.value = state.targetLang;
  }

  function renderStyles() {
    const host = $('style-chips');
    if (host) {
      host.textContent = '';
      for (const s of allStyles()) {
        const chip = el('button', 'chip' + (s.id === state.styleId ? ' is-active' : ''));
        chip.title = s.description || s.name;
        chip.append(el('span', 'chip-icon', s.icon || '✦'), el('span', '', s.name));
        chip.addEventListener('click', () => selectStyle(s.id));
        host.appendChild(chip);
      }
    }
    const select = $('style-select');
    if (select) {
      select.textContent = '';
      for (const s of allStyles()) {
        const o = el('option', '', (s.icon ? s.icon + ' ' : '') + s.name);
        o.value = s.id;
        o.title = s.description || s.name;
        select.appendChild(o);
      }
      select.value = state.styleId;
    }
    $('polish-style-name').textContent = currentStyle().name;
  }

  function renderTargetHead() {
    const polish = shownMode() === 'polish';
    const wordBadge = $('word-badge');
    if (wordBadge) wordBadge.hidden = !(state.wordMode && !polish);
    $('target-label').textContent = polish ? '润色结果' : '译文';
    const badge = $('target-badge');
    if (polish) {
      badge.textContent = currentStyle().name;
      badge.title = '';
    } else if (state.targetLang === 'auto') {
      badge.textContent = QUICK ? '自动' : state.autoRule || '自动';
      badge.title = state.autoRule || '';
    } else {
      badge.textContent = langName(state.targetLang);
      badge.title = '';
    }
    $('result-empty-text').textContent = polish ? '润色结果将实时出现在这里' : '译文将实时出现在这里';
  }

  function updateCount() {
    const n = $('source-text').value.length;
    $('char-count').textContent = n + ' 字符';
  }

  /* ---------------- 模式与风格 ---------------- */
  // 用户选择的模式（翻译 / 润色）：只在用户主动切换时改变，并立即保存
  function syncModeButtons() {
    document.querySelectorAll(ROOT + ' .mode-btn').forEach((b) => {
      const on = b.dataset.mode === state.mode;
      b.classList.toggle('is-active', on);
      b.setAttribute('aria-selected', String(on));
    });
  }

  // 界面上按哪个模式展示：载入历史记录时按那条记录的模式显示，但不改动用户的选择
  function shownMode() {
    return state.loaded ? state.loaded.mode : state.mode;
  }

  function applyModeUi() {
    const polish = shownMode() === 'polish';
    $('lang-row').hidden = polish;
    $('polish-hint').hidden = !polish;
    $('view-switch').hidden = !(polish && state.config.general.showDiff);
    if (!polish) state.view = 'clean';
    syncViewSwitch();
    renderTargetHead();
  }

  function clearLoaded() {
    if (!state.loaded) return;
    state.loaded = null;
    applyModeUi();
  }

  function setMode(mode, opts = {}) {
    state.mode = mode;
    state.loaded = null;
    syncModeButtons();
    applyModeUi();
    state.config.general.lastMode = mode;
    if (!opts.silent) {
      // 立即落盘：模式选择必须保持到用户下次主动更改
      persist();
      run(true);
    }
  }

  function selectStyle(id, opts = {}) {
    state.styleId = id;
    state.config.general.lastStyle = id;
    renderStyles();
    renderTargetHead();
    if (!opts.silent) {
      // 立即落盘：风格选择必须保持到用户下次主动更改
      persist();
      run(true);
    }
  }

  function syncViewSwitch() {
    document.querySelectorAll((QUICK ? '[data-el="view-switch"]' : '#view-switch') + ' button').forEach((b) => b.classList.toggle('is-active', b.dataset.view === state.view));
  }

  /* ---------------- 任务运行 ---------------- */
  function acceptTask(id) {
    if (!id) return false;
    if (id === state.taskId) return true;
    const ts = Number(String(id).slice(1));
    return Number.isFinite(ts) && ts >= state.minTs - 15;
  }

  function setStatus(kind, text) {
    const dot = $('status-dot');
    dot.className = 'status-dot' + (kind === 'busy' ? ' busy' : kind === 'done' ? ' done' : kind === 'error' ? ' error' : '');
    $('status-text').textContent = text;
  }

  function setStreaming(on) {
    state.streaming = on;
    $('btn-stop').hidden = !on;
    $('btn-rerun').hidden = on;
    if (on) setStatus('busy', state.mode === 'polish' ? '正在润色…' : '正在翻译…');
    renderResult();
  }

  function clearError() {
    $('result-error').hidden = true;
    $('result-error').textContent = '';
  }

  function showError(message) {
    const box = $('result-error');
    box.textContent = message;
    box.hidden = false;
    setStatus('error', '出错了');
    renderResult();
  }

  function resetResult() {
    clearLoaded();
    state.wordMode = false;
    renderTargetHead();
    state.result = '';
    state.resultSource = '';
    state.taskId = null;
    clearError();
    $('elapsed').textContent = '';
    setStreaming(false);
    setStatus('idle', '就绪');
    renderResult();
  }

  function cancelCurrent() {
    clearTimeout(state.debounceTimer);
    if (state.taskId || state.streaming) invoke('cancel_task').catch(() => {});
    state.taskId = null;
    state.streaming = false;
    state.minTs = Date.now();
    $('btn-stop').hidden = true;
    $('btn-rerun').hidden = false;
  }

  function scheduleRun() {
    clearTimeout(state.debounceTimer);
    if (!state.config.general.autoTranslate) return;
    state.debounceTimer = setTimeout(() => run(false), 700);
  }

  async function run(force) {
    clearLoaded();
    state.wordMode = false;
    renderTargetHead();
    const text = $('source-text').value;
    if (!text.trim()) {
      resetResult();
      return;
    }
    if (!force && !state.config.general.autoTranslate) return;
    cancelCurrent();
    state.minTs = Date.now();
    state.result = '';
    state.resultSource = text;
    $('elapsed').textContent = '';
    clearError();
    setStreaming(true);
    try {
      const id = await invoke('start_task', {
        payload: {
          mode: state.mode,
          styleId: state.styleId,
          sourceLang: state.sourceLang,
          targetLang: state.targetLang,
          text,
        },
      });
      if (acceptTask(id) && state.streaming) state.taskId = id;
    } catch (err) {
      state.streaming = false;
      $('btn-stop').hidden = true;
      $('btn-rerun').hidden = false;
      showError(String(err));
    }
  }

  /* ---------------- 结果渲染（含润色对比） ---------------- */
  function tokenize(s) {
    return s.match(/\s+|[A-Za-z0-9_]+|[\u3040-\u30ff\u3400-\u9fff]|[^\sA-Za-z0-9_\u3040-\u30ff\u3400-\u9fff]/g) || [];
  }

  function diffOps(a, b) {
    let start = 0;
    while (start < a.length && start < b.length && a[start] === b[start]) start++;
    let endA = a.length;
    let endB = b.length;
    while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) {
      endA--;
      endB--;
    }
    const ops = [];
    const push = (op, t) => {
      if (!t) return;
      const last = ops[ops.length - 1];
      if (last && last[0] === op) last[1] += t;
      else ops.push([op, t]);
    };
    if (start) push('eq', a.slice(0, start).join(''));
    const midA = a.slice(start, endA);
    const midB = b.slice(start, endB);
    const n = midA.length;
    const m = midB.length;
    if (n * m > 2000000) {
      push('del', midA.join(''));
      push('ins', midB.join(''));
    } else if (n === 0 || m === 0) {
      push('del', midA.join(''));
      push('ins', midB.join(''));
    } else {
      const w = m + 1;
      const dp = new Int32Array((n + 1) * w);
      for (let i = n - 1; i >= 0; i--) {
        for (let j = m - 1; j >= 0; j--) {
          dp[i * w + j] = midA[i] === midB[j] ? dp[(i + 1) * w + j + 1] + 1 : Math.max(dp[(i + 1) * w + j], dp[i * w + j + 1]);
        }
      }
      let i = 0;
      let j = 0;
      while (i < n && j < m) {
        if (midA[i] === midB[j]) {
          push('eq', midA[i]);
          i++;
          j++;
        } else if (dp[(i + 1) * w + j] >= dp[i * w + j + 1]) {
          push('del', midA[i++]);
        } else {
          push('ins', midB[j++]);
        }
      }
      while (i < n) push('del', midA[i++]);
      while (j < m) push('ins', midB[j++]);
    }
    if (endA < a.length) push('eq', a.slice(endA).join(''));
    return ops;
  }

  // 词语释义的排版：第一行首选译名；「词性：…」各行单独成行并突出词性；「例：…」为例句
  const POS_LINE = /^(\p{L}[\p{L} \/·、-]{1,15})\s*[:：]\s*(.*)$/u;

  function renderWordResult(node, text) {
    node.textContent = '';
    const lines = text.split('\n');
    let seenHead = false;
    for (const raw of lines) {
      const line = raw.trim();
      if (!line) continue;
      if (!seenHead) {
        seenHead = true;
        node.appendChild(el('div', 'word-head', line));
        continue;
      }
      const isExample = /^(例|例句|Example|Examples)\s*[:：]/i.test(line);
      const m = isExample ? null : line.match(POS_LINE);
      if (m) {
        const row = el('div', 'word-pos');
        row.append(el('span', 'word-pos-name', m[1]), el('span', 'word-pos-sep', '：'), el('span', 'word-pos-body', m[2]));
        node.appendChild(row);
      } else if (isExample) {
        node.appendChild(el('div', 'word-ex', line));
      } else {
        node.appendChild(el('div', 'word-line', line));
      }
    }
  }

  function renderResult() {
    const node = $('result');
    const has = state.result.length > 0;
    const diff = state.view === 'diff' && shownMode() === 'polish' && !state.streaming && has && state.resultSource;
    node.classList.toggle('is-streaming', state.streaming);
    node.classList.toggle('diff', Boolean(diff));
    node.classList.toggle('is-word', state.wordMode);
    if (diff) {
      node.textContent = '';
      for (const [op, text] of diffOps(tokenize(state.resultSource), tokenize(state.result))) {
        if (op === 'eq') node.appendChild(document.createTextNode(text));
        else node.appendChild(el(op === 'ins' ? 'ins' : 'del', '', text));
      }
    } else if (state.wordMode && !state.streaming && has) {
      renderWordResult(node, state.result);
    } else {
      node.textContent = state.result;
    }
    $('result-empty').hidden = has || state.streaming || !$('result-error').hidden;
    $('btn-copy').disabled = !has;
    $('btn-replace').disabled = !has;
    const wrap = $('result-wrap');
    if (state.streaming) wrap.scrollTop = wrap.scrollHeight;
  }

  /* ---------------- 复制与替换 ---------------- */
  async function copyResult() {
    if (!state.result) return;
    try {
      await invoke('copy_text', { text: state.result });
      toast('已复制到剪贴板');
    } catch (err) {
      toast('复制失败：' + err);
    }
  }

  async function replaceResult() {
    let text = state.result;
    if (!text.trim()) return;
    // 词语释义包含多个义项与例句，替换原文时只填入第一行的首选译名
    if (state.wordMode) {
      const first = text.split('\n').map((l) => l.trim()).find((l) => l);
      if (first) text = first;
    }
    try {
      await invoke('replace_selection', { text });
    } catch (err) {
      await invoke('copy_text', { text }).catch(() => {});
      toast(String(err) === 'NO_TARGET' ? '没有捕获到来源窗口，结果已复制到剪贴板' : '无法切回原窗口，结果已复制到剪贴板');
    }
  }

  /* ---------------- 历史记录 ---------------- */
  function renderHistory() {
    const host = $('history-list');
    host.textContent = '';
    if (!state.history.length) {
      host.appendChild(el('div', 'h-empty', '还没有历史记录。\n翻译或润色完成后会自动保存在这里。'));
      return;
    }
    for (const item of state.history) {
      const row = el('div', 'h-item');
      const meta = el('div', 'h-meta');
      meta.append(
        el('span', 'h-tag' + (item.mode === 'polish' ? ' polish' : ''), item.mode === 'polish' ? '润色' : '翻译'),
        el('span', '', item.styleName || ''),
        el('span', '', formatTime(item.time))
      );
      row.append(meta, el('div', 'h-src', item.source), el('div', 'h-res', item.result));
      const del = el('button', 'h-del');
      del.title = '删除';
      del.innerHTML = SVG.trash;
      del.addEventListener('click', async (e) => {
        e.stopPropagation();
        state.history = state.history.filter((x) => x.id !== item.id);
        renderHistory();
        await invoke('delete_history', { id: item.id }).catch(() => {});
      });
      row.appendChild(del);
      row.addEventListener('click', () => loadHistoryItem(item));
      host.appendChild(row);
    }
  }

  function loadHistoryItem(item) {
    cancelCurrent();
    // 载入历史记录不改动当前的模式、风格与语言选择：只有用户主动切换才会变
    state.loaded = { mode: item.mode === 'polish' ? 'polish' : 'translate' };
    state.view = 'clean';
    renderLangs();
    renderStyles();
    applyModeUi();
    $('source-text').value = item.source;
    updateCount();
    state.result = item.result;
    state.resultSource = item.source;
    clearError();
    setStreaming(false);
    setStatus('done', '已载入历史记录 · ' + (item.mode === 'polish' ? '润色' : '翻译') + (item.styleName ? ' · ' + item.styleName : ''));
    renderResult();
    toggleDrawer(false);
  }

  function toggleDrawer(open) {
    const drawer = $('history-drawer');
    const willOpen = open === undefined ? !drawer.classList.contains('is-open') : open;
    if (willOpen) {
      invoke('get_history').then((items) => {
        state.history = items || [];
        renderHistory();
      }).catch(() => renderHistory());
    }
    drawer.classList.toggle('is-open', willOpen);
    drawer.setAttribute('aria-hidden', String(!willOpen));
  }

  /* ---------------- 快捷键 ---------------- */
  function shortcutDefaults() {
    return { ...DEFAULT_SHORTCUTS, ...(state.defaultShortcuts || {}) };
  }
  function shortcutsConfig() {
    return { ...shortcutDefaults(), ...(state.config && state.config.shortcuts ? state.config.shortcuts : {}) };
  }
  // 当前生效的某个快捷键（如 sc('replace')）
  function sc(key) {
    return shortcutsConfig()[key] || DEFAULT_SHORTCUTS[key] || '';
  }
  const KEY_ALIASES = {
    esc: 'escape', escape: 'escape', space: ' ', up: 'arrowup', arrowup: 'arrowup', down: 'arrowdown', arrowdown: 'arrowdown',
    left: 'arrowleft', arrowleft: 'arrowleft', right: 'arrowright', arrowright: 'arrowright', del: 'delete', delete: 'delete',
    ins: 'insert', insert: 'insert', return: 'enter', enter: 'enter', pgup: 'pageup', pageup: 'pageup', pgdn: 'pagedown', pagedown: 'pagedown',
    backspace: 'backspace', tab: 'tab', home: 'home', end: 'end',
  };
  function normKey(k) {
    if (k === undefined || k === null) return '';
    const v = String(k).toLowerCase();
    return KEY_ALIASES[v] || v;
  }
  const KEY_DISPLAY = {
    ' ': 'Space', enter: 'Enter', tab: 'Tab', escape: 'Esc', backspace: 'Backspace', delete: 'Del', insert: 'Ins',
    arrowup: 'Up', arrowdown: 'Down', arrowleft: 'Left', arrowright: 'Right', home: 'Home', end: 'End', pageup: 'PgUp', pagedown: 'PgDn', ',': ',',
  };
  function keyDisplay(k) {
    const n = normKey(k);
    if (KEY_DISPLAY[n]) return KEY_DISPLAY[n];
    return n.length === 1 ? n.toUpperCase() : n.charAt(0).toUpperCase() + n.slice(1);
  }
  // 解析连按形式："DoubleCtrl+D"、"DoubleCtrl+Shift+D"
  function parseDouble(text) {
    const m = String(text || '').trim().match(/^double\s*(.+)$/i);
    if (!m) return null;
    const parts = m[1].split('+').map((x) => x.trim()).filter(Boolean);
    if (parts.length < 2) return null;
    const out = { double: true, ctrl: false, alt: false, shift: false, meta: false, key: normKey(parts.pop()) };
    for (const raw of parts) {
      const mod = raw.toLowerCase();
      if (mod === 'ctrl' || mod === 'control') out.ctrl = true;
      else if (mod === 'alt') out.alt = true;
      else if (mod === 'shift') out.shift = true;
      else if (mod === 'win' || mod === 'meta' || mod === 'super') out.meta = true;
      else return null;
    }
    if (!out.key) return null;
    return out;
  }
  function modifierNames(p) {
    const mods = [];
    if (p.ctrl) mods.push('Ctrl');
    if (p.alt) mods.push('Alt');
    if (p.shift) mods.push('Shift');
    if (p.meta) mods.push('Win');
    return mods;
  }
  // 把 "Ctrl+Shift+D" 显示成 ['Ctrl','Shift','D']；"DoubleCtrl+D" 显示成 ['Ctrl','D','D']
  function splitShortcut(text) {
    const t = String(text || '').trim();
    const d = parseDouble(t);
    if (d) {
      const k = keyDisplay(d.key);
      return [...modifierNames(d), k, k];
    }
    return t.split('+').map((x) => x.trim()).filter(Boolean).map((x) => keyDisplay(x));
  }
  function parseShortcut(text) {
    const t = String(text || '').trim();
    if (!t) return null;
    if (/^double/i.test(t)) return parseDouble(t);
    const parts = t.split('+').map((x) => x.trim()).filter(Boolean);
    if (parts.length < 1) return null;
    if (parts.length === 1) {
      // 单键（无修饰键）交由调用方按作用域校验；只有 Esc 与功能键可用于窗口内快捷键
      return { ctrl: false, alt: false, shift: false, meta: false, key: normKey(parts[0]) };
    }
    const key = normKey(parts.pop());
    const out = { ctrl: false, alt: false, shift: false, meta: false, key };
    for (const raw of parts) {
      const m = raw.toLowerCase();
      if (m === 'ctrl' || m === 'control') out.ctrl = true;
      else if (m === 'alt') out.alt = true;
      else if (m === 'shift') out.shift = true;
      else if (m === 'win' || m === 'meta' || m === 'super') out.meta = true;
      else return null;
    }
    return out;
  }
  function matchShortcut(e, text) {
    const p = parseShortcut(text);
    if (!p || p.double) return false;
    return Boolean(e.ctrlKey) === p.ctrl && Boolean(e.altKey) === p.alt && Boolean(e.shiftKey) === p.shift && Boolean(e.metaKey) === p.meta && normKey(e.key) === p.key;
  }
  const MODIFIER_KEYS = ['control', 'shift', 'alt', 'meta', 'os', 'altgraph', 'capslock', 'numlock', 'scrolllock', 'dead', 'process', 'unidentified'];
  const GLOBAL_KEYS = new Set(['enter', 'tab', 'escape', 'space', 'backspace', 'delete', 'insert', 'home', 'end', 'pageup', 'pagedown', 'arrowup', 'arrowdown', 'arrowleft', 'arrowright']);
  for (const c of 'abcdefghijklmnopqrstuvwxyz0123456789') GLOBAL_KEYS.add(c);
  for (const ch of [44, 46, 47, 59, 39, 91, 93, 92, 45, 61, 96]) GLOBAL_KEYS.add(String.fromCharCode(ch));
  for (let i = 1; i <= 24; i++) GLOBAL_KEYS.add('f' + i);

  // 把键盘事件转成 "Ctrl+Shift+C" 形式的绑定字符串；只按了修饰键时返回 null
  function shortcutFromEvent(e) {
    const k = normKey(e.key);
    if (!k || MODIFIER_KEYS.includes(k)) return null;
    const mods = [];
    if (e.ctrlKey) mods.push('Ctrl');
    if (e.altKey) mods.push('Alt');
    if (e.shiftKey) mods.push('Shift');
    if (e.metaKey) mods.push('Win');
    const display = k === ' ' ? 'Space'
      : ['enter', 'tab', 'escape', 'backspace', 'delete', 'insert', 'home', 'end', 'pageup', 'pagedown', 'arrowup', 'arrowdown', 'arrowleft', 'arrowright'].includes(k) || /^f\d{1,2}$/.test(k) || k.length === 1
        ? keyDisplay(k)
        : null;
    if (!display) return null;
    return [...mods, display].join('+');
  }

  const ABOUT_SHORTCUTS = [
    ['wake', '在任意软件中唤醒并翻译选中文字'],
    ['show', '显示 / 聚焦主窗口'],
    ['contextmenu', '在光标处弹出 Translune 翻译 / 润色菜单'],
    ['replace', '把结果替换回原软件中的选中文字'],
    ['rerun', '立即重新生成'],
    ['toggleMode', '切换翻译 / 润色'],
    ['copy', '复制结果'],
    ['history', '历史记录'],
    ['settings', '打开设置'],
    ['hide', '隐藏窗口'],
  ];
  function renderAboutShortcuts() {
    const host = $('about-shortcuts');
    if (!host) return;
    host.textContent = '';
    for (const [key, label] of ABOUT_SHORTCUTS) {
      const row = el('div');
      // Ctrl + 鼠标右键不是键盘快捷键，单独渲染
      const parts = key === 'contextmenu' ? ['Ctrl', '鼠标右键'] : splitShortcut(sc(key));
      for (const part of parts) row.appendChild(el('kbd', '', part));
      row.appendChild(el('span', '', label));
      host.appendChild(row);
    }
  }

  function renderShortcutsList() {
    const host = $('shortcuts-list');
    if (!host) return;
    host.textContent = '';
    if (!state.shortcutsDraft) state.shortcutsDraft = shortcutsConfig();
    const draft = state.shortcutsDraft;
    for (const def of SHORTCUT_DEFS) {
      const row = el('div', 'shortcut-row');
      const info = el('div', 'shortcut-info');
      info.append(el('div', 'shortcut-label', def.label), el('div', 'shortcut-desc', def.desc));
      row.appendChild(info);
      const capturing = state.capturing && state.capturing.key === def.key;
      const btn = el('button', 'shortcut-btn' + (capturing ? ' is-capturing' : ''));
      btn.type = 'button';
      btn.title = '点击后按下新的快捷键';
      btn.textContent = capturing ? (state.capturing.lastCombo ? state.capturing.lastCombo + ' …' : '请按下快捷键…') : (draft[def.key] || DEFAULT_SHORTCUTS[def.key]);
      btn.addEventListener('click', () => startCapture(def.key));
      row.appendChild(btn);
      host.appendChild(row);
    }
    const hint = $('shortcuts-capture-hint');
    if (hint) hint.textContent = state.capturing ? (state.capturing.hint || '正在录制：按 Esc 取消；全局快捷键需要包含 Ctrl / Alt / Shift。') : '';
  }

  const DOUBLE_CAPTURE_MS = 700;
  let captureTimer = null;
  function clearCaptureTimer() {
    if (captureTimer) {
      clearTimeout(captureTimer);
      captureTimer = null;
    }
  }
  function startCapture(key) {
    clearCaptureTimer();
    state.capturing = { key, lastCombo: null, lastTime: 0, hint: '' };
    renderShortcutsList();
  }
  function stopCapture() {
    clearCaptureTimer();
    state.capturing = null;
    renderShortcutsList();
  }
  function assignShortcut(key, value) {
    if (!state.shortcutsDraft) state.shortcutsDraft = shortcutsConfig();
    state.shortcutsDraft[key] = value;
    renderShortcutsList();
  }
  // 同一作用域内不能重复；「连按两次 X」与普通组合键 X 也互相冲突（第一次按键就会触发对方）
  function shortcutConflict(def, value) {
    const draft = state.shortcutsDraft || shortcutsConfig();
    const norm = String(value || '').toLowerCase();
    const normDouble = norm.startsWith('double');
    const normPlain = normDouble ? norm.slice(6) : norm;
    return SHORTCUT_DEFS.find((d) => {
      if (d.key === def.key || Boolean(d.global) !== Boolean(def.global)) return false;
      const cur = String(draft[d.key] || DEFAULT_SHORTCUTS[d.key] || '').toLowerCase();
      if (cur === norm) return true;
      const curDouble = cur.startsWith('double');
      if (curDouble === normDouble) return false;
      return (curDouble ? cur.slice(6) : cur) === normPlain;
    });
  }
  function tryAssignShortcut(def, value) {
    const other = shortcutConflict(def, value);
    if (other) {
      toast('这个快捷键已被「' + other.label + '」占用');
      return false;
    }
    assignShortcut(def.key, value);
    stopCapture();
    return true;
  }
  // 录制快捷键期间的键盘处理：拦截事件，不触发窗口内快捷键
  function handleCaptureKey(e) {
    const cap = state.capturing;
    if (!cap) return false;
    const def = SHORTCUT_DEFS.find((d) => d.key === cap.key);
    if (!def) return false;
    e.preventDefault();
    e.stopPropagation();
    const k = normKey(e.key);
    if (!k || MODIFIER_KEYS.includes(k)) return true;
    // Esc 取消录制（不带修饰键时）
    if (k === 'escape' && !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey) {
      stopCapture();
      return true;
    }
    const combo = shortcutFromEvent(e);
    if (!combo) return true;
    const parsed = parseShortcut(combo);
    if (!parsed) return true;
    const hasMod = parsed.ctrl || parsed.alt || parsed.shift || parsed.meta;
    if (def.global) {
      if (!hasMod) {
        toast('全局快捷键需要包含 Ctrl / Alt / Shift');
        return true;
      }
      if (!GLOBAL_KEYS.has(parsed.key)) {
        toast('全局快捷键不支持这个按键');
        return true;
      }
    } else if (!hasMod && !/^f\d{1,2}$/.test(parsed.key) && parsed.key !== 'escape') {
      toast('窗口内快捷键需要包含 Ctrl / Alt / Shift（功能键与 Esc 除外）');
      return true;
    }
    // 支持连按的快捷键（唤醒）：同一组合键连按两次录成「连按两次 X」；只按一次则稍后落为普通组合键 X
    if (def.allowDouble && hasMod) {
      const now = Date.now();
      if (cap.lastCombo === combo && now - cap.lastTime <= DOUBLE_CAPTURE_MS) {
        clearCaptureTimer();
        tryAssignShortcut(def, 'Double' + combo);
        return true;
      }
      cap.lastCombo = combo;
      cap.lastTime = now;
      clearCaptureTimer();
      cap.hint = '已记录 ' + combo + '：再按一次 ' + combo + ' 设为「连按两次 ' + combo + '」；只按一次则设为 ' + combo + '；按 Esc 取消。';
      renderShortcutsList();
      captureTimer = setTimeout(() => {
        captureTimer = null;
        const cur = state.capturing;
        if (!cur || cur.key !== def.key || cur.lastCombo !== combo) return;
        tryAssignShortcut(def, combo);
      }, DOUBLE_CAPTURE_MS);
      return true;
    }
    tryAssignShortcut(def, combo);
    return true;
  }

  /* ---------------- 设置 ---------------- */
  function setSwitch(id, value) {
    $(id).setAttribute('aria-checked', String(Boolean(value)));
  }
  function getSwitch(id) {
    return $(id).getAttribute('aria-checked') === 'true';
  }

  function activateTab(name) {
    document.querySelectorAll('#settings-tabs .tab').forEach((t) => t.classList.toggle('is-active', t.dataset.tab === name));
    document.querySelectorAll('.tab-panel').forEach((p) => p.classList.toggle('is-active', p.dataset.panel === name));
    if (name === 'styles') renderStylesList();
    if (name === 'shortcuts') renderShortcutsList();
  }

  // 模型详情页的表单：按给定的 API 配置填充
  function fillApiForm(a) {
    const sel = $('cfg-provider');
    sel.textContent = '';
    for (const p of PROVIDERS) {
      const o = el('option', '', p.name);
      o.value = p.id;
      sel.appendChild(o);
    }
    sel.value = PROVIDERS.some((p) => p.id === a.provider) ? a.provider : 'custom';
    $('cfg-baseurl').value = a.baseUrl || '';
    $('cfg-apikey').value = a.apiKey || '';
    $('cfg-apikey').type = 'password';
    $('cfg-apikey-toggle').textContent = '显示';
    $('cfg-model').value = a.model || '';
    $('cfg-format').value = a.format === 'qwen-mt' ? 'qwen-mt' : 'chat';
    syncProviderHints();
    $('cfg-temp').value = a.temperature;
    $('cfg-temp-val').textContent = Number(a.temperature).toFixed(2);
  }

  function fillSettingsForm() {
    const g = state.config.general;
    fillApiForm(state.config.api);
    document.querySelectorAll('#cfg-theme button').forEach((b) => b.classList.toggle('is-active', b.dataset.value === g.theme));
    $('cfg-fontsize').value = g.fontSize;
    $('cfg-fontsize-val').textContent = g.fontSize;
    setSwitch('cfg-autotranslate', g.autoTranslate);
    setSwitch('cfg-showdiff', g.showDiff);
    setSwitch('cfg-worddetail', g.wordDetail !== false);
    setSwitch('cfg-autoswitch', g.autoSwitchModel !== false);
    setSwitch('cfg-contextmenu', g.contextMenu !== false);
    setSwitch('cfg-autohide', g.autoHide);
    setSwitch('cfg-ontop', g.alwaysOnTop);
    setSwitch('cfg-autostart', g.autoStart);
    setSwitch('cfg-starthidden', g.startHidden);
    $('cfg-test-result').textContent = '';
    $('cfg-test-result').className = 'test-result';
    $('settings-hint').textContent = '';
    $('about-version').textContent = 'v' + (state.version || '');
  }

  // 根据所选服务商刷新可选模型列表与说明；根据接口格式刷新格式说明
  function syncFormatHint() {
    const mt = $('cfg-format').value === 'qwen-mt';
    $('cfg-format-hint').textContent = mt
      ? 'Qwen MT 翻译接口：只发送一条用户消息并附带 translation_options；不支持润色。'
      : '通用对话接口：发送系统提示词（风格要求）与原文，适用于大多数服务商。';
  }

  function syncProviderHints() {
    const p = PROVIDERS.find((x) => x.id === $('cfg-provider').value);
    const list = $('cfg-model-list');
    list.textContent = '';
    for (const m of (p && p.models) || []) {
      const o = el('option');
      o.value = m;
      list.appendChild(o);
    }
    syncFormatHint();
  }

  function readApiForm() {
    return {
      provider: $('cfg-provider').value,
      baseUrl: $('cfg-baseurl').value.trim(),
      apiKey: $('cfg-apikey').value.trim(),
      model: $('cfg-model').value.trim(),
      temperature: Number($('cfg-temp').value),
      format: $('cfg-format').value === 'qwen-mt' ? 'qwen-mt' : 'chat',
    };
  }

  function openSettings(tab) {
    fillSettingsForm();
    openModelList();
    state.shortcutsDraft = shortcutsConfig();
    state.capturing = null;
    activateTab(tab || 'api');
    $('settings-modal').hidden = false;
  }

  function closeSettings() {
    state.capturing = null;
    $('settings-modal').hidden = true;
  }

  async function saveSettings() {
    // 停在模型 API 页的详情视图时，先把填好的模型存下来，避免关掉设置就丢了
    const onApiTab = (document.querySelector('#settings-tabs .tab.is-active') || {}).dataset;
    if (state.modelView === 'detail' && onApiTab && onApiTab.tab === 'api') {
      try {
        await saveModelFromForm({ silent: true });
      } catch (err) {
        $('settings-hint').textContent = String(err);
        return;
      }
    }
    const cfg = cloneConfig();
    const g = cfg.general;
    g.theme = document.querySelector('#cfg-theme button.is-active').dataset.value;
    g.fontSize = Number($('cfg-fontsize').value);
    g.autoTranslate = getSwitch('cfg-autotranslate');
    g.showDiff = getSwitch('cfg-showdiff');
    g.wordDetail = getSwitch('cfg-worddetail');
    g.autoSwitchModel = getSwitch('cfg-autoswitch');
    g.contextMenu = getSwitch('cfg-contextmenu');
    g.autoHide = getSwitch('cfg-autohide');
    g.alwaysOnTop = getSwitch('cfg-ontop');
    g.autoStart = getSwitch('cfg-autostart');
    g.startHidden = getSwitch('cfg-starthidden');
    cfg.shortcuts = { ...shortcutDefaults(), ...(state.shortcutsDraft || shortcutsConfig()) };
    try {
      await invoke('save_config', { config: cfg });
      state.config = cfg;
      state.shortcutsDraft = null;
      state.capturing = null;
      applyAppearance();
      setMode(state.mode, { silent: true });
      renderStyles();
      renderModelPicker();
      renderAboutShortcuts();
      closeSettings();
      toast('设置已保存');
    } catch (err) {
      $('settings-hint').textContent = String(err);
    }
  }

  async function testConnection() {
    const btn = $('cfg-test');
    const out = $('cfg-test-result');
    btn.disabled = true;
    out.className = 'test-result';
    out.textContent = '正在连接…';
    try {
      const r = await invoke('test_connection', { api: readApiForm() });
      out.className = 'test-result ' + (r.ok ? 'ok' : 'err');
      out.textContent = r.ok ? r.message + '（' + r.latency_ms + ' ms）' : r.message;
    } catch (err) {
      out.className = 'test-result err';
      out.textContent = String(err);
    } finally {
      btn.disabled = false;
    }
  }

  function renderStylesList() {
    const host = $('styles-list');
    if (!host) return;
    host.textContent = '';
    const list = allStyles();
    list.forEach((s) => {
      const row = el('div', 'style-row');
      row.dataset.id = s.id;
      // 排序：按住这一行（或左侧手柄）直接拖动
      const grip = el('div', 's-drag');
      grip.innerHTML = SVG.grip;
      grip.title = '按住拖动调整顺序';
      row.appendChild(grip);
      row.appendChild(el('div', 's-icon', s.icon || '✦'));
      const main = el('div', 's-main');
      const name = el('div', 's-name');
      name.appendChild(el('span', '', s.name));
      if (s.builtin) name.appendChild(el('span', 'tag-builtin', '内置'));
      main.append(name, el('div', 's-desc', s.description || '—'));
      row.appendChild(main);
      // 编辑 / 删除：内置与自定义风格都可用
      const actions = el('div', 's-actions');
      const edit = el('button', 'ghost-btn s-act', '编辑');
      edit.type = 'button';
      edit.addEventListener('click', () => openStyleModal(s.id));
      const del = el('button', 'ghost-btn s-act del', '删除');
      del.type = 'button';
      del.disabled = list.length <= 1;
      del.title = list.length <= 1 ? '至少保留一个风格' : '删除风格';
      del.addEventListener('click', () => deleteStyleById(s.id));
      actions.append(edit, del);
      row.appendChild(actions);
      host.appendChild(row);
    });
    bindStyleDrag(host);
  }

  // 拖动排序：列表只绑定一次，按下时再取当前行
  function bindStyleDrag(host) {
    if (host.dataset.dragBound === '1') return;
    host.dataset.dragBound = '1';
    host.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      if (e.target.closest('button')) return;
      const row = e.target.closest('.style-row');
      if (!row || row.parentElement !== host) return;
      startStyleDrag(e, host, row);
    });
  }

  function startStyleDrag(e, host, row) {
    const startX = e.clientX;
    const startY = e.clientY;
    const rect = row.getBoundingClientRect();
    let dragging = false;
    let ghost = null;
    const finish = async (commit) => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onCancel);
      if (!dragging) return;
      if (ghost) ghost.remove();
      row.classList.remove('is-dragging');
      document.body.classList.remove('is-sorting');
      const order = [...host.querySelectorAll('.style-row')].map((r) => r.dataset.id);
      const list = allStyles();
      const next = order.map((id) => list.find((s) => s.id === id)).filter(Boolean);
      const unchanged = next.length === list.length && next.every((s, i) => s.id === list[i].id);
      if (!commit || unchanged) {
        renderStylesList();
        return;
      }
      const cfg = cloneConfig();
      cfg.styles = next.map((s) => ({ ...s }));
      await persistStyles(cfg);
    };
    const onMove = (ev) => {
      if (!dragging) {
        if (Math.abs(ev.clientY - startY) < 4 && Math.abs(ev.clientX - startX) < 4) return;
        dragging = true;
        ghost = row.cloneNode(true);
        ghost.classList.add('s-ghost');
        ghost.style.width = rect.width + 'px';
        ghost.style.left = rect.left + 'px';
        ghost.style.top = rect.top + 'px';
        document.body.appendChild(ghost);
        row.classList.add('is-dragging');
        document.body.classList.add('is-sorting');
      }
      ghost.style.transform = 'translate(' + (ev.clientX - startX) + 'px,' + (ev.clientY - startY) + 'px)';
      // 指针越过某一行的中线就把被拖动的行插到它前面
      let target = null;
      for (const r of host.querySelectorAll('.style-row')) {
        if (r === row) continue;
        const b = r.getBoundingClientRect();
        if (ev.clientY < b.top + b.height / 2) {
          target = r;
          break;
        }
      }
      if (target) host.insertBefore(row, target);
      else host.appendChild(row);
    };
    const onUp = () => { finish(true); };
    const onCancel = () => { finish(false); };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onCancel);
  }
  /// 保存风格列表（新增 / 编辑 / 删除 / 排序共用），并刷新风格栏与列表
  async function persistStyles(cfg, message) {
    try {
      await invoke('save_config', { config: cfg });
      state.config = cfg;
      renderStyles();
      renderTargetHead();
      renderStylesList();
      if (message) toast(message);
      return true;
    } catch (err) {
      toast('保存失败：' + err);
      return false;
    }
  }

  // 恢复默认设置：保留模型 API，把通用设置、快捷键与风格恢复为出厂默认。
  // 需要点两次确认，避免误触把自定义风格和快捷键清掉。
  let resetArmedAt = 0;
  async function resetAllSettings(btn) {
    const label = '恢复默认设置';
    if (Date.now() - resetArmedAt > 3000) {
      resetArmedAt = Date.now();
      btn.textContent = '再点一次确认恢复';
      btn.classList.add('is-armed');
      $('settings-hint').textContent = '将恢复通用设置、快捷键与风格；模型 API 保持不变。';
      setTimeout(() => {
        if (Date.now() - resetArmedAt >= 3000) {
          btn.textContent = label;
          btn.classList.remove('is-armed');
          $('settings-hint').textContent = '';
        }
      }, 3100);
      return;
    }
    resetArmedAt = 0;
    btn.textContent = label;
    btn.classList.remove('is-armed');
    try {
      const def = await invoke('default_config');
      const cfg = cloneConfig();
      cfg.general = { ...(def.general || {}) };
      cfg.shortcuts = { ...(def.shortcuts || shortcutDefaults()) };
      cfg.styles = ((def.styles && def.styles.length ? def.styles : state.builtinStyles) || []).map((s) => ({ ...s }));
      await invoke('save_config', { config: cfg });
      state.config = cfg;
      if (def.shortcuts) state.defaultShortcuts = def.shortcuts;
      state.shortcutsDraft = null;
      state.capturing = null;
      const g = cfg.general;
      state.mode = g.lastMode === 'polish' ? 'polish' : 'translate';
      state.styleId = allStyles().some((s) => s.id === g.lastStyle) ? g.lastStyle : allStyles()[0].id;
      state.sourceLang = state.langs.some((l) => l.code === g.sourceLang) ? g.sourceLang : 'auto';
      state.targetLang = state.langs.some((l) => l.code === g.targetLang) ? g.targetLang : 'auto';
      applyAppearance();
      renderLangs();
      renderStyles();
      renderModelPicker();
      setMode(state.mode, { silent: true });
      renderStylesList();
      renderShortcutsList();
      renderAboutShortcuts();
      fillSettingsForm();
      openModelList();
      $('settings-hint').textContent = '';
      toast('已恢复默认设置（模型 API 保持不变）');
    } catch (err) {
      $('settings-hint').textContent = String(err);
    }
  }

  async function resetStyles() {
    const defaults = (state.builtinStyles || []).map((s) => ({ ...s }));
    if (!defaults.length) return;
    const cfg = cloneConfig();
    cfg.styles = defaults;
    if (!defaults.some((s) => s.id === state.styleId)) state.styleId = defaults[0].id;
    cfg.general.lastStyle = state.styleId;
    await persistStyles(cfg, '已恢复默认风格');
  }

  /* ---------------- 风格编辑（内置与自定义都可编辑） ---------------- */
  function openStyleModal(id) {
    state.editingStyleId = id || null;
    const s = id ? allStyles().find((x) => x.id === id) : null;
    $('style-modal-title').textContent = s ? '编辑风格' : '新建风格';
    $('style-icon').value = s ? s.icon : '✦';
    $('style-name').value = s ? s.name : '';
    $('style-desc').value = s ? s.description : '';
    $('style-translate').value = s ? s.translatePrompt : '';
    $('style-polish').value = s ? s.polishPrompt : '';
    $('style-delete').hidden = !s;
    $('style-modal').hidden = false;
    setTimeout(() => $('style-name').focus(), 40);
  }

  function closeStyleModal() {
    $('style-modal').hidden = true;
  }

  async function saveStyle() {
    const name = $('style-name').value.trim();
    if (!name) {
      toast('请填写风格名称');
      $('style-name').focus();
      return;
    }
    const list = allStyles().map((s) => ({ ...s }));
    const id = state.editingStyleId || 'c' + Date.now();
    const idx = list.findIndex((s) => s.id === id);
    const style = {
      id,
      name,
      icon: $('style-icon').value.trim() || '✦',
      description: $('style-desc').value.trim(),
      translatePrompt: $('style-translate').value.trim(),
      polishPrompt: $('style-polish').value.trim(),
      builtin: idx >= 0 ? Boolean(list[idx].builtin) : false,
    };
    if (idx >= 0) list[idx] = style;
    else list.push(style);
    const cfg = cloneConfig();
    cfg.styles = list;
    try {
      await invoke('save_config', { config: cfg });
      state.config = cfg;
      closeStyleModal();
      selectStyle(style.id);
      renderStylesList();
      toast('风格已保存');
    } catch (err) {
      toast('保存失败：' + err);
    }
  }

  async function deleteStyleById(id) {
    const list = allStyles();
    if (list.length <= 1) {
      toast('至少保留一个风格');
      return;
    }
    const remaining = list.filter((s) => s.id !== id).map((s) => ({ ...s }));
    const cfg = cloneConfig();
    cfg.styles = remaining;
    const nextId = remaining[0].id;
    const wasSelected = state.styleId === id;
    if (wasSelected) state.styleId = nextId;
    if (cfg.general.lastStyle === id || !remaining.some((s) => s.id === cfg.general.lastStyle)) cfg.general.lastStyle = state.styleId;
    const ok = await persistStyles(cfg);
    if (ok) {
      closeStyleModal();
      toast('风格已删除，可在风格管理里「恢复默认」');
    }
  }

  async function deleteStyle() {
    const id = state.editingStyleId;
    if (!id) return;
    await deleteStyleById(id);
  }

  /* ---------------- 小窗：拖动分隔条调整原文区与结果区的大小 ---------------- */
  function bindSplitter() {
    const splitter = $('q-splitter');
    const sourcePane = document.querySelector('#quick .q-source');
    if (!splitter || !sourcePane) return;
    const MIN_SOURCE = 72;
    const MIN_TARGET = 120;
    const maxSource = () => {
      const quick = $('quick').getBoundingClientRect().height;
      const head = document.querySelector('#quick .q-head').getBoundingClientRect().height;
      const foot = document.querySelector('#quick .q-foot').getBoundingClientRect().height;
      const bar = document.querySelector('#quick .q-target .q-bar').getBoundingClientRect().height;
      return Math.max(MIN_SOURCE, quick - head - foot - bar - splitter.getBoundingClientRect().height - MIN_TARGET);
    };
    const apply = (h) => { sourcePane.style.height = Math.round(Math.min(Math.max(h, MIN_SOURCE), maxSource())) + 'px'; };
    let dragging = false;
    let startY = 0;
    let startH = 0;
    // 拖动与松开在窗口级监听：不依赖指针捕获，鼠标移出分隔条也不会中断
    const onMove = (e) => {
      if (!dragging) return;
      // 鼠标左键已松开（松开事件没送达）时结束拖动，避免窗口跟着光标跑
      if ((e.buttons & 1) === 0) {
        onUp();
        return;
      }
      apply(startH + (e.clientY - startY));
    };
    const onUp = () => {
      if (!dragging) return;
      dragging = false;
      splitter.classList.remove('is-dragging');
      document.body.classList.remove('is-resizing');
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
    };
    splitter.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      dragging = true;
      startY = e.clientY;
      startH = sourcePane.getBoundingClientRect().height;
      splitter.classList.add('is-dragging');
      document.body.classList.add('is-resizing');
      // 阻止默认行为后不会自动获得焦点，这里显式聚焦，方便随后用方向键微调
      splitter.focus({ preventScroll: true });
      // 指针捕获在部分环境不生效，失败无妨：窗口级监听仍能收到拖动
      try { splitter.setPointerCapture(e.pointerId); } catch (_) {}
      window.addEventListener('pointermove', onMove);
      window.addEventListener('pointerup', onUp);
      window.addEventListener('pointercancel', onUp);
    });
    splitter.addEventListener('dblclick', () => { sourcePane.style.height = ''; });
    splitter.addEventListener('keydown', (e) => {
      if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
      e.preventDefault();
      apply(sourcePane.getBoundingClientRect().height + (e.key === 'ArrowUp' ? -12 : 12));
    });
    // 窗口变矮时把原文区收回来，保证结果区仍然可见
    window.addEventListener('resize', () => apply(sourcePane.getBoundingClientRect().height));
  }

  /* ---------------- 事件绑定 ---------------- */
  function bind() {
    $('mode-switch').addEventListener('click', (e) => {
      const btn = e.target.closest('.mode-btn');
      if (btn && btn.dataset.mode !== state.mode) setMode(btn.dataset.mode);
    });

    $('source-text').addEventListener('input', () => {
      state.quick = false;
      updateCount();
      scheduleRun();
    });
    $('source-text').addEventListener('keydown', (e) => {
      if (matchShortcut(e, sc('replace'))) {
        e.preventDefault();
        replaceResult();
      }
    });

    $('source-lang').addEventListener('change', (e) => {
      state.sourceLang = e.target.value;
      state.config.general.sourceLang = state.sourceLang;
      persistSoon();
      run(true);
    });
    $('target-lang').addEventListener('change', (e) => {
      state.targetLang = e.target.value;
      state.config.general.targetLang = state.targetLang;
      renderTargetHead();
      persistSoon();
      run(true);
    });
    $('btn-swap').addEventListener('click', () => {
      if (state.sourceLang === 'auto') {
        toast('请先选择具体的源语言再交换');
        return;
      }
      const t = state.sourceLang;
      state.sourceLang = state.targetLang;
      state.targetLang = t;
      state.config.general.sourceLang = state.sourceLang;
      state.config.general.targetLang = state.targetLang;
      renderLangs();
      renderTargetHead();
      persistSoon();
      run(true);
    });

    $('view-switch').addEventListener('click', (e) => {
      const btn = e.target.closest('button');
      if (!btn) return;
      state.view = btn.dataset.view;
      syncViewSwitch();
      renderResult();
    });

    $('btn-stop').addEventListener('click', () => {
      cancelCurrent();
      setStatus('idle', '已停止');
      renderResult();
    });
    $('btn-rerun').addEventListener('click', () => run(true));
    $('btn-copy').addEventListener('click', copyResult);
    $('btn-replace').addEventListener('click', replaceResult);

    if (QUICK) {
      $('style-select').addEventListener('change', (e) => selectStyle(e.target.value));
      $('q-open-main').addEventListener('click', () => invoke('open_in_main', { text: $('source-text').value }));
      $('q-close').addEventListener('click', () => invoke('hide_quick'));
      bindSplitter();
      return;
    }

    $('btn-clear').addEventListener('click', () => {
      $('source-text').value = '';
      updateCount();
      resetResult();
      $('source-text').focus();
    });


    $('btn-history').addEventListener('click', () => toggleDrawer());
    $('btn-history-close').addEventListener('click', () => toggleDrawer(false));
    $('btn-clear-history').addEventListener('click', async () => {
      state.history = [];
      renderHistory();
      await invoke('clear_history').catch(() => {});
    });

    $('btn-theme').addEventListener('click', () => {
      // 标题栏按钮始终切到另一个明确的主题（不再回到「跟随系统」）
      state.config.general.theme = effectiveTheme() === 'dark' ? 'light' : 'dark';
      applyAppearance();
      persistSoon();
    });
    $('btn-settings').addEventListener('click', () => openSettings('api'));
    $('banner-settings').addEventListener('click', () => openSettings('api'));
    $('btn-new-style').addEventListener('click', () => openStyleModal(null));
    $('btn-min').addEventListener('click', () => invoke('minimize_window'));
    $('btn-close').addEventListener('click', () => invoke('hide_window'));

    // 设置弹窗
    $('settings-close').addEventListener('click', closeSettings);
    $('settings-cancel').addEventListener('click', closeSettings);
    $('settings-reset').addEventListener('click', (e) => resetAllSettings(e.currentTarget));
    $('settings-save').addEventListener('click', saveSettings);
    $('settings-tabs').addEventListener('click', (e) => {
      const tab = e.target.closest('.tab');
      if (tab) activateTab(tab.dataset.tab);
    });
    $('settings-modal').addEventListener('mousedown', (e) => {
      if (e.target === $('settings-modal')) closeSettings();
    });
    $('cfg-provider').addEventListener('change', (e) => {
      const p = PROVIDERS.find((x) => x.id === e.target.value);
      if (p && p.id !== 'custom') {
        $('cfg-baseurl').value = p.baseUrl;
        $('cfg-model').value = p.model;
        $('cfg-format').value = p.format || 'chat';
      }
      syncProviderHints();
    });
    $('cfg-format').addEventListener('change', syncFormatHint);
    $('cfg-apikey-toggle').addEventListener('click', () => {
      const input = $('cfg-apikey');
      const show = input.type === 'password';
      input.type = show ? 'text' : 'password';
      $('cfg-apikey-toggle').textContent = show ? '隐藏' : '显示';
    });
    $('cfg-temp').addEventListener('input', (e) => {
      $('cfg-temp-val').textContent = Number(e.target.value).toFixed(2);
    });
    $('cfg-fontsize').addEventListener('input', (e) => {
      $('cfg-fontsize-val').textContent = e.target.value;
    });
    $('cfg-theme').addEventListener('click', (e) => {
      const btn = e.target.closest('button');
      if (!btn) return;
      document.querySelectorAll('#cfg-theme button').forEach((b) => b.classList.toggle('is-active', b === btn));
    });
    const toggleSwitch = (sw) => sw.setAttribute('aria-checked', String(sw.getAttribute('aria-checked') !== 'true'));
    document.querySelectorAll('.switch').forEach((sw) => {
      sw.addEventListener('click', () => toggleSwitch(sw));
    });
    // 整行可点：点击说明文字也能切换开关
    document.querySelectorAll('.row').forEach((row) => {
      const sw = row.querySelector('.switch');
      if (!sw) return;
      row.addEventListener('click', (e) => {
        if (e.target.closest('button, input, select, a, .seg-mini')) return;
        toggleSwitch(sw);
      });
    });
    $('cfg-test').addEventListener('click', testConnection);
    $('models-add').addEventListener('click', () => openModelDetail(null));
    $('model-detail-save').addEventListener('click', () => {
      saveModelFromForm().catch((err) => { $('settings-hint').textContent = String(err); });
    });
    $('model-detail-cancel').addEventListener('click', openModelList);
    $('model-detail-delete').addEventListener('click', () => {
      if (state.editingModelId) deleteModel(state.editingModelId);
    });
    const modelSelect = $('model-select');
    if (modelSelect) modelSelect.addEventListener('change', (e) => switchModel(e.target.value));
    $('styles-new').addEventListener('click', () => openStyleModal(null));
    $('styles-reset').addEventListener('click', resetStyles);
    $('shortcuts-reset').addEventListener('click', () => {
      state.shortcutsDraft = shortcutDefaults();
      state.capturing = null;
      renderShortcutsList();
    });

    // 风格弹窗
    $('style-close').addEventListener('click', closeStyleModal);
    $('style-cancel').addEventListener('click', closeStyleModal);
    $('style-save').addEventListener('click', saveStyle);
    $('style-delete').addEventListener('click', deleteStyle);
    $('style-modal').addEventListener('mousedown', (e) => {
      if (e.target === $('style-modal')) closeStyleModal();
    });

  }

  function bindGlobal() {
    // 录制快捷键时优先拦截键盘事件
    document.addEventListener('keydown', handleCaptureKey, true);
    document.addEventListener('keydown', (e) => {
      if (state.capturing) return;
      const styleModal = $('style-modal');
      const settingsModal = $('settings-modal');
      const drawer = $('history-drawer');
      // Esc 先用于关闭弹窗 / 抽屉；没有可关闭的内容时再交给「隐藏窗口」快捷键处理
      if (e.key === 'Escape') {
        if (styleModal && !styleModal.hidden) { closeStyleModal(); return; }
        if (settingsModal && !settingsModal.hidden) { closeSettings(); return; }
        if (drawer && drawer.classList.contains('is-open')) { toggleDrawer(false); return; }
      }
      if (modalOpen()) return;
      const active = document.activeElement;
      const typing = active && (active.tagName === 'INPUT' || active.tagName === 'TEXTAREA' || active.isContentEditable);
      if (matchShortcut(e, sc('replace'))) {
        e.preventDefault();
        replaceResult();
      } else if (matchShortcut(e, sc('rerun'))) {
        e.preventDefault();
        run(true);
      } else if (matchShortcut(e, sc('toggleMode'))) {
        e.preventDefault();
        setMode(state.mode === 'translate' ? 'polish' : 'translate');
      } else if (matchShortcut(e, sc('copy'))) {
        e.preventDefault();
        copyResult();
      } else if (!QUICK && matchShortcut(e, sc('history'))) {
        e.preventDefault();
        toggleDrawer();
      } else if (!QUICK && matchShortcut(e, sc('settings'))) {
        e.preventDefault();
        openSettings('api');
      } else if (matchShortcut(e, sc('hide'))) {
        // 在输入框里打字时，单键快捷键（例如 Esc）仍然生效；其他单键不允许设为窗口快捷键
        if (!typing || e.ctrlKey || e.altKey || e.metaKey || normKey(e.key) === 'escape') {
          e.preventDefault();
          invoke(QUICK ? 'hide_quick' : 'hide_window');
        }
      }
    });

    // 失焦自动隐藏（与 DeepL 一致）
    window.addEventListener('focus', () => {
      state.hasFocus = true;
      state.focusAt = Date.now();
      // 主题为「跟随系统」时，窗口重新获得焦点就再读一次系统外观
      if (state.config && state.config.general.theme === 'system') {
        invoke('get_system_theme').then((t) => {
          const v = t === 'light' ? 'light' : 'dark';
          if (v !== state.systemTheme) {
            state.systemTheme = v;
            applyAppearance();
          }
        }).catch(() => {});
      }
    });
    window.addEventListener('blur', () => {
      const g = state.config && state.config.general;
      if (!g || !g.autoHide || modalOpen() || !state.hasFocus) return;
      if (Date.now() - state.focusAt < 350) return;
      invoke(QUICK ? 'hide_quick' : 'hide_window');
    });
  }

  /* ---------------- 初始化 ---------------- */
  async function init() {
    const data = await invoke('bootstrap');
    state.config = data.config;
    state.builtinStyles = data.builtinStyles || [];
    state.defaultShortcuts = data.defaultShortcuts || null;
    state.systemTheme = data.systemTheme === 'light' ? 'light' : 'dark';
    state.langs = data.langs || [];
    state.history = data.history || [];
    state.version = data.version;
    state.autoRule = data.autoRule || '';
    $('target-lang').title = '目标语言（' + (state.autoRule || '自动') + '）';

    if (!Array.isArray(state.config.styles) || !state.config.styles.length) state.config.styles = (state.builtinStyles || []).map((s) => ({ ...s }));
    state.config.shortcuts = shortcutsConfig();
    const g = state.config.general;
    state.mode = g.lastMode === 'polish' ? 'polish' : 'translate';
    state.styleId = allStyles().some((s) => s.id === g.lastStyle) ? g.lastStyle : allStyles()[0].id;
    state.sourceLang = state.langs.some((l) => l.code === g.sourceLang) ? g.sourceLang : 'auto';
    state.targetLang = state.langs.some((l) => l.code === g.targetLang) ? g.targetLang : 'auto';

    applyAppearance();
    renderLangs();
    renderStyles();
    renderModelPicker();
    setMode(state.mode, { silent: true });
    updateCount();
    renderResult();
    bind();
    bindGlobal();
    renderAboutShortcuts();

    // 任务元信息：是否为单个词语的词典式释义
    await listen('llm-meta', (e) => {
      const p = e.payload || {};
      if (!acceptTask(p.id)) return;
      state.wordMode = Boolean(p.word_mode);
      renderTargetHead();
      renderResult();
    });
    await listen('llm-chunk', (e) => {
      const p = e.payload || {};
      if (!acceptTask(p.id)) return;
      state.result += p.delta || '';
      renderResult();
    });
    await listen('llm-done', (e) => {
      const p = e.payload || {};
      if (!acceptTask(p.id)) return;
      if (p.text) state.result = p.text;
      state.taskId = null;
      $('elapsed').textContent = typeof p.elapsed_ms === 'number' ? (p.elapsed_ms / 1000).toFixed(1) + ' 秒' : '';
      setStreaming(false);
      if (p.cancelled) setStatus('idle', '已停止');
      else setStatus('done', state.mode === 'polish' ? '润色完成 · ' + currentStyle().name : '翻译完成');
      renderResult();
      const drawer = $('history-drawer');
      if (drawer && drawer.classList.contains('is-open')) toggleDrawer(true);
    });
    await listen('llm-error', (e) => {
      const p = e.payload || {};
      if (!acceptTask(p.id)) return;
      state.taskId = null;
      state.streaming = false;
      $('btn-stop').hidden = true;
      $('btn-rerun').hidden = false;
      showError(p.message || '未知错误');
    });
    // 两个窗口各听各的事件名：主界面 main-capture，小窗 quick-capture
    await listen(QUICK ? 'quick-capture' : 'main-capture', (e) => {
      const cap = readCapture(e.payload);
      if (cap.mode && cap.mode !== state.mode) applyRequestedMode(cap.mode);
      const text = cap.text;
      state.quick = true;
      $('source-text').value = text;
      updateCount();
      state.loaded = null;
      state.result = '';
      clearError();
      setStreaming(false);
      if (text.trim()) run(true);
      else {
        renderResult();
        $('source-text').focus();
      }
    });
    // 自动切换模型：当前模型不可用或额度用完时，后端换用其他模型并通知界面
    await listen('model-switched', (e) => {
      const p = e.payload || {};
      toast('「' + (p.from || '当前模型') + '」不可用或额度已用完，已自动切换到「' + (p.to || '其他模型') + '」');
    });
    if (!QUICK) await listen('open-settings', () => openSettings('api'));
    // 主界面已打开时，唤醒的文字直接交给主界面处理
    await listen('open-in-main', (e) => {
      const cap = readCapture(e.payload);
      if (cap.mode && cap.mode !== state.mode) applyRequestedMode(cap.mode);
      const text = cap.text;
      state.quick = false;
      $('source-text').value = text;
      updateCount();
      state.loaded = null;
      state.result = '';
      clearError();
      setStreaming(false);
      if (text.trim()) run(true);
      else renderResult();
    });
    // 另一个窗口保存了设置（风格、语言、外观）时同步过来
    await listen('config-changed', (e) => {
      const cfg = e.payload;
      if (!cfg || !cfg.general) return;
      state.config = cfg;
      state.mode = cfg.general.lastMode === 'polish' ? 'polish' : 'translate';
      syncModeButtons();
      if (allStyles().some((s) => s.id === cfg.general.lastStyle)) state.styleId = cfg.general.lastStyle;
      if (state.langs.some((l) => l.code === cfg.general.sourceLang)) state.sourceLang = cfg.general.sourceLang;
      if (state.langs.some((l) => l.code === cfg.general.targetLang)) state.targetLang = cfg.general.targetLang;
      applyAppearance();
      renderLangs();
      renderStyles();
      renderModelPicker();
      applyModeUi();
      renderAboutShortcuts();
      const stylesList = $('styles-list');
      if (stylesList) renderStylesList();
      if (!$('settings-modal').hidden && state.modelView === 'list') renderModelsList();
      if (!$('shortcuts-list') || state.capturing) return;
      if (!$('settings-modal').hidden) {
        state.shortcutsDraft = shortcutsConfig();
        renderShortcutsList();
      }
    });
  }

  init().catch((err) => {
    console.error(err);
    const box = $('result-error');
    box.textContent = '初始化失败：' + err;
    box.hidden = false;
  });
})();
