# GraphEditor

Interactive node-based blueprint and flowchart editor with pan/zoom, port wiring, undo/redo, subgraphs, and execution.

## Declarative
```html
<!-- Blueprint -->
<div data-ms-graph-editor data-ms-config='{"mode":"blueprint","title":"Math Flow"}'></div>

<!-- Flowchart -->
<div data-ms-graph-editor data-ms-config='{"mode":"flowchart","edgeStyle":"orthogonal","title":"Approval Flow"}'></div>
```

## JS API & Graph Engine
```js
const ge = MS.graphEditor('#editor', {
  mode: 'all', // 'blueprint' | 'flowchart' | 'all'
  edgeStyle: 'curve', // 'curve' | 'straight' | 'orthogonal'
  graph: MS.graph.createGraph('Pipeline'),
});
```
- `MS.graph`: `createGraph`, `createGraphNode`, `connectGraphNodes`, `pruneGraphEdges`, `parseGraph`, `runGraph`, `orientFlowGraph`, `graphNodeTypes`, `edgeStyles`.
- Events: `ms:graph-change` (`detail: { graph }`).
