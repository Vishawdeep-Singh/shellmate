// The files the jelly made in this chat, each as a card with a preview and buttons to open it or find it in Finder.

import { FileIcon, FileSpreadsheetIcon, FileTextIcon, FolderOpenIcon, ExternalLinkIcon } from "lucide-react";
import { Streamdown } from "streamdown";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import type { Preview, ResultFile } from "./types";

function sizeLabel(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

function summary(file: ResultFile): string {
  if (file.preview?.kind === "table") {
    const rows = file.preview.total_rows;
    return `Spreadsheet · ${rows} ${rows === 1 ? "row" : "rows"}`;
  }
  if (file.preview?.kind === "text") return `Document · ${sizeLabel(file.bytes)}`;
  return sizeLabel(file.bytes);
}

function PreviewView({ preview }: { preview: Preview }) {
  if (preview.kind === "text") {
    return (
      <div className="result-preview">
        <Streamdown className="text-sm leading-relaxed select-text">{preview.text}</Streamdown>
      </div>
    );
  }
  return (
    <div className="result-preview">
      <Table>
        <TableHeader>
          <TableRow>
            {preview.header.map((column, index) => (
              <TableHead key={index}>{column}</TableHead>
            ))}
          </TableRow>
        </TableHeader>
        <TableBody>
          {preview.rows.map((row, rowIndex) => (
            <TableRow key={rowIndex}>
              {row.map((cell, cellIndex) => (
                <TableCell key={cellIndex} className="max-w-72 truncate select-text" title={cell}>
                  {/^https?:\/\//.test(cell) ? cell.replace(/^https?:\/\/(www\.)?/, "") : cell}
                </TableCell>
              ))}
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </div>
  );
}

const ICONS = { table: FileSpreadsheetIcon, text: FileTextIcon };

interface ResultFilesProps {
  files: ResultFile[];
  onOpen: (name: string) => void;
  onShow: (name: string) => void;
}

export function ResultFiles({ files, onOpen, onShow }: ResultFilesProps) {
  return (
    <div className="flex flex-col gap-3">
      {files.map((file) => {
        const Icon = file.preview ? ICONS[file.preview.kind] : FileIcon;
        return (
          <Card key={file.name} size="sm" className="result-card">
            <CardHeader>
              <CardTitle className="flex items-center gap-2">
                <Icon className="size-4 text-muted-foreground" />
                {file.name}
                <Badge variant="secondary">Ready</Badge>
              </CardTitle>
              <CardDescription>{summary(file)}</CardDescription>
              <CardAction className="flex gap-1.5">
                <Button variant="ghost" size="sm" onClick={() => onShow(file.name)}>
                  <FolderOpenIcon data-icon="inline-start" />
                  Show in Finder
                </Button>
                <Button variant="outline" size="sm" onClick={() => onOpen(file.name)}>
                  <ExternalLinkIcon data-icon="inline-start" />
                  Open
                </Button>
              </CardAction>
            </CardHeader>
            {file.preview && (
              <CardContent>
                <PreviewView preview={file.preview} />
              </CardContent>
            )}
          </Card>
        );
      })}
    </div>
  );
}
