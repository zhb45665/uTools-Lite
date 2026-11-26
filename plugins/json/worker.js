importScripts("core.js");
self.onmessage = ({ data }) => {
  try { self.postMessage({ id: data.id, ...JsonTools.process(data.text, data.action, data.indent) }); }
  catch (error) { self.postMessage({ id: data.id, error: { message: error.message, position: error.position, line: error.line, column: error.column } }); }
};
