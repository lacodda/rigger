import { useQuery } from '@tanstack/react-query'
import { ResizeEdges } from '@/components/ui/window-frame'
import { queries } from '@/lib/query'
import { RecordGate } from '@/shell/RecordGate'
import { Shell } from '@/shell/Shell'
import { Splash } from '@/shell/Splash'

/** The window: the screens over a record that can be worked on, and what to do
 *  about one that cannot. */
export function App() {
  const record = useQuery(queries.record())
  return (
    <>
      <ResizeEdges />
      {record.isPending ? (
        <Splash />
      ) : record.data?.state === 'ready' ? (
        <Shell />
      ) : (
        <RecordGate record={record.data} problem={record.error} />
      )}
    </>
  )
}
