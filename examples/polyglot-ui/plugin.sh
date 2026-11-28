#!/usr/bin/env sh
# Reference polyglot KITE plugin speaking the NDJSON UI protocol (docs/PLUGIN_PROTOCOL.md).
# Any binary or script (Rust, Go, Node, Bash, Python) can emit this exact JSON contract.

while IFS= read -r line; do
  case "$line" in
    *'"op":"event"'*|*'"op": "event"'*)
      case "$line" in
        *'"result_id":"open-form"'*|*'"result_id": "open-form"'*)
          printf '%s\n' '{"type":"view","nodes":[{"type":"form","id":"demo-form","props":{"title":"Create Service Check","description":"Rendered natively by KITE Qt6 NodeView from plain JSON.","submit_text":"Save"},"events":{"submit":{}},"children":[{"type":"label","id":"l1","props":{"text":"Service Name"}},{"type":"text_input","id":"service","props":{"text":"","placeholder":"api-gateway"}},{"type":"label","id":"l2","props":{"text":"Environment"}},{"type":"select","id":"env","props":{"options":["dev","staging","prod"],"value":"prod"}}]}]}'
          ;;
        *'"result_id":"demo-form"'*|*'"result_id": "demo-form"'*)
          printf '%s\n' '{"type":"toast","title":"Check Saved","body":"Submitted form inputs received from KITE NodeView.","is_error":false}'
          ;;
        *)
          printf '%s\n' '{"type":"ok"}'
          ;;
      esac
      ;;
    *)
      printf '%s\n' '{"status":"ok","catalog":{"layout":"list_detail","placeholder":"Search polyglot UI examples…"},"results":[{"id":"svc-health","title":"Cluster Health Summary","subtitle":"list_detail + markdown preview","icon":"network-server","kind":"copy","value":"kubectl get nodes","tag":"Detail","preview":{"type":"markdown","id":"prev-1","props":{"text":"### Cluster Status\n\n- **Nodes:** `3/3 Ready`\n- **Protocol:** `NDJSON stdin/stdout`\n- Rendered via shared Qt6 `DetailPanel` + `NodeView`."}}},{"id":"open-form","title":"Open Interactive Form","subtitle":"Push a declarative form Node tree","icon":"document-edit","kind":"plugin_action","value":{"result_id":"open-form","value":""},"tag":"Form","push":true}]}'
      ;;
  esac
done
