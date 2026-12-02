export function downloadCsv(fileName, csvText) {
  if (typeof document === "undefined" || typeof URL === "undefined" || typeof Blob === "undefined")
    return false;
  const blob = new Blob([csvText], { type: "text/csv;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  try {
    const link = document.createElement("a");
    link.href = url;
    link.download = fileName;
    link.hidden = true;
    document.body.appendChild(link);
    link.click();
    link.remove();
    return true;
  } finally {
    URL.revokeObjectURL(url);
  }
}
