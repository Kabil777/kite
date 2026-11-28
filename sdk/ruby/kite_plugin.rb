# frozen_string_literal: true

require 'json'

module KitePlugin
  module Layout
    LIST        = 'list'
    GRID        = 'grid'
    STRIP       = 'strip'
    LIST_DETAIL = 'list_detail'
    EMOJI_GRID  = 'emoji_grid'
  end

  module SelectionStyle
    BORDER = 'border'
    FILL   = 'fill'
    ZOOM   = 'zoom'
  end

  module_function

  def scoped_id(raw_id)
    s = raw_id.to_s
    return s if s.start_with?('plugin:')

    pid = ENV.fetch('KITE_PLUGIN_ID', 'plugin')
    pid = 'plugin' if pid.empty?
    "plugin:#{pid}:#{s}"
  end

  def catalog(**opts)
    opts.compact
  end

  def markdown_node(id, text)
    { type: 'markdown', id: id.to_s, props: { text: text.to_s } }
  end

  def label_node(id, text, wrap: true)
    { type: 'label', id: id.to_s, props: { text: text.to_s, wrap: wrap } }
  end

  def image_preview_node(id, source, alt: '')
    { type: 'image_preview', id: id.to_s, props: { source: source.to_s, alt: alt.to_s } }
  end

  def form_node(id, title: '', description: '', submit_text: 'Submit', children: [])
    {
      type: 'form',
      id: id.to_s,
      props: { title: title, description: description, submit_text: submit_text },
      events: { submit: {} },
      children: children
    }
  end

  def text_input_node(id, text: '', placeholder: '', password: false)
    { type: 'text_input', id: id.to_s, props: { text: text, placeholder: placeholder, password: password } }
  end

  def select_node(id, options:, value: '')
    { type: 'select', id: id.to_s, props: { options: options, value: value } }
  end

  def copy_result(id, title, value, **extra)
    { id: scoped_id(id), title: title.to_s, icon: 'edit-copy', kind: 'copy', value: value.to_s }.merge(extra)
  end

  def exec_result(id, title, argv, **extra)
    { id: scoped_id(id), title: title.to_s, icon: 'utilities-terminal', kind: 'exec', value: argv }.merge(extra)
  end

  def activate_result(id, title, value: '', push: false, **extra)
    {
      id: scoped_id(id),
      title: title.to_s,
      icon: 'application-x-executable',
      kind: 'plugin_action',
      value: { result_id: id.to_s, value: value },
      push: push
    }.merge(extra)
  end

  def view(results: [], nodes: [], actions: [], filters: nil, catalog: nil, error: nil, toast: nil)
    {
      results: results,
      nodes: nodes,
      actions: actions,
      filters: filters || (catalog && catalog[:filters]) || [],
      catalog: catalog,
      error: error,
      toast: toast
    }
  end

  def serve(on_search:, on_event: nil, input: $stdin, output: $stdout)
    pid = ENV.fetch('KITE_PLUGIN_ID', 'plugin')
    pid = 'plugin' if pid.empty?
    proto_out = output
    $stdout = $stderr if output.equal?($stdout)

    send_line = lambda do |obj|
      proto_out.write(JSON.generate(obj) + "\n")
      proto_out.flush
    end

    input.each_line do |raw|
      line = raw.strip
      next if line.empty?

      begin
        req = JSON.parse(line)
        host = { plugin_id: pid, settings: req['settings'] || {} }
        if req['op'] == 'event'
          if on_event.nil?
            send_line.call({ type: 'ok' })
            next
          end
          ev_name = req['event'] || (req['result_id'] == 'catalog' ? 'filter' : 'activate')
          ev = {
            node_id: req['result_id'].to_s,
            name: ev_name,
            value: req['value'],
            inputs: req['inputs'] || {},
            query: req['query'].to_s
          }
          res = on_event.call(ev, host) || { type: 'ok' }
          if res[:type] == 'toast' || res['type'] == 'toast'
            send_line.call({ type: 'toast', title: res[:title] || res['title'], body: res[:body] || res['body'] || '', is_error: !!(res[:is_error] || res['is_error']) })
          elsif res[:type] == 'view' || res['type'] == 'view'
            send_line.call(res)
          else
            send_line.call({ type: 'ok' })
          end
        else
          v = on_search.call(req['query'].to_s, host) || view
          send_line.call({ status: 'ok' }.merge(v))
        end
      rescue StandardError => e
        send_line.call({ status: 'error', type: 'toast', title: 'Plugin Error', body: e.message, is_error: true, error: e.message })
      end
    end
  end
end
