import { useRef } from 'react'
import { Button } from './Button'
import './FileUpload.css'

interface FileUploadProps {
  onFileSelect: (file: File) => void
  uploading?: boolean
}

export function FileUpload({ onFileSelect, uploading }: FileUploadProps) {
  const inputRef = useRef<HTMLInputElement>(null)

  const handleChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0]
    if (file) {
      onFileSelect(file)
      if (inputRef.current) inputRef.current.value = ''
    }
  }

  return (
    <div className="file-upload">
      <input ref={inputRef} type="file" onChange={handleChange} className="file-input" />
      <Button
        variant="secondary"
        size="sm"
        onClick={() => inputRef.current?.click()}
        disabled={uploading}
      >
        {uploading ? 'アップロード中...' : 'ファイルを添付'}
      </Button>
    </div>
  )
}
