import readline from 'node:readline';

function scopedId(rawId) {
  if (rawId.startsWith('plugin:')) return rawId;
  const pid = process.env.KITE_PLUGIN_ID || 'plugin';
  return `plugin:${pid}:${rawId}`;
}

export const Nodes = {
  markdown: (id, text) => ({ type: 'markdown', id, props: { text } }),
  label: (id, text, wrap = true) => ({ type: 'label', id, props: { text, wrap } }),
  imagePreview: (id, source, alt = '') => ({ type: 'image_preview', id, props: { source, alt } }),
  textInput: (id, { text = '', placeholder = '', password = false } = {}) => ({
    type: 'text_input', id, props: { text, placeholder, password },
  }),
  select: (id, options, value = '') => ({ type: 'select', id, props: { options, value } }),
  button: (id, text, variant = 'secondary') => ({
    type: 'button', id, props: { text, variant }, events: { activate: {} },
  }),
  form: (id, { title = '', description = '', error = '', submitText = 'Submit' } = {}, children = []) => ({
    type: 'form',
    id,
    props: { title, description, error, submit_text: submitText },
    events: { submit: {} },
    children,
  }),
};

export const Results = {
  copy: (id, title, value, extra = {}) => ({
    id: scopedId(id), title, icon: 'edit-copy', kind: 'copy', value, ...extra,
  }),
  exec: (id, title, argv, extra = {}) => ({
    id: scopedId(id), title, icon: 'utilities-terminal', kind: 'exec', value: argv, ...extra,
  }),
  activate: (id, title, value = '', push = false, extra = {}) => ({
    id: scopedId(id),
    title,
    icon: 'application-x-executable',
    kind: 'plugin_action',
    value: { result_id: id, value },
    push,
    ...extra,
  }),
};

export async function serve(onSearch, onEvent = null, inputStream = process.stdin, outputStream = process.stdout) {
  const pluginId = process.env.KITE_PLUGIN_ID || 'plugin';
  // Protect stdout NDJSON stream if running on stdio
  if (outputStream === process.stdout) {
    console.log = (...args) => console.error(...args);
  }
  const send = (obj) => outputStream.write(`${JSON.stringify(obj)}\n`);
  const rl = readline.createInterface({ input: inputStream, crlfDelay: Infinity });

  for await (const raw of rl) {
    const line = raw.trim();
    if (!line) continue;
    try {
      const req = JSON.parse(line);
      const host = { pluginId, settings: req.settings || {} };
      if (req.op === 'event') {
        if (!onEvent) {
          send({ type: 'ok' });
          continue;
        }
        const evName = req.event || (req.result_id === 'catalog' ? 'filter' : 'activate');
        const res = await onEvent({
          node_id: req.result_id || '',
          name: evName,
          value: req.value,
          inputs: req.inputs || {},
          query: req.query || '',
        }, host);
        if (!res || res.type === 'ok') {
          send({ type: 'ok' });
        } else if (res.type === 'toast') {
          send({ type: 'toast', title: res.title || '', body: res.body || res.message || '', is_error: Boolean(res.is_error || res.tone === 'error') });
        } else {
          send({
            type: 'view',
            results: res.results || [],
            nodes: res.nodes || [],
            actions: res.actions || [],
            filters: res.filters || res.catalog?.filters || [],
            catalog: res.catalog || null,
            error: res.error || null,
            toast: res.toast || null,
          });
        }
      } else {
        const view = (await onSearch(req.query || '', host)) || {};
        send({
          status: 'ok',
          results: view.results || [],
          nodes: view.nodes || [],
          actions: view.actions || [],
          filters: view.filters || view.catalog?.filters || [],
          catalog: view.catalog || null,
          error: view.error || null,
          toast: view.toast || null,
        });
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      send({ status: 'error', type: 'toast', title: 'Plugin Error', body: msg, is_error: true, error: msg });
    }
  }
}
