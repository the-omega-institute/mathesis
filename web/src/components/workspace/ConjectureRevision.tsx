import { useState, type FormEvent } from 'react';
import '../../styles/research.css';
import { useApi } from '../../api/context';
import {
  PROCESSING_CONSENT_TEXT,
  PROCESSING_CONSENT_VERSION,
  type Submission,
} from '../../api/types';
import { conjectureSupplements, type EvidenceInput } from '../../lib/sourceBundle';
import { AttachmentPreview } from '../AttachmentPreview';
import { EvidencePicker } from '../EvidenceFiles';
import { LatexText } from '../Markdown';
import { Field, InlineError } from '../ui';

export function ConjectureRevision({
  submission,
  onChange,
}: {
  submission: Submission;
  onChange: (s: Submission) => void;
}) {
  const api = useApi();
  const current = submission.versions.at(-1);
  const initial = current?.typed_conjecture;
  const [typed, setTyped] = useState(
    initial ?? {
      title: submission.title,
      statement: (submission.claims[0] ?? submission.extracted[0])?.statement ?? '',
      background: submission.abstract_text,
      origin: '',
    },
  );
  const [note, setNote] = useState('');
  const [consent, setConsent] = useState(false);
  const [evidence, setEvidence] = useState<EvidenceInput[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  async function submit(event: FormEvent) {
    event.preventDefault();
    if (!typed.title.trim() || !typed.statement.trim() || !note.trim() || !consent) {
      setError('Give a title, statement, change note and agreement to AI processing.');
      return;
    }
    setError(null);
    setBusy(true);
    try {
      onChange(
        await api.uploadConjectureVersion(
          submission.id,
          typed,
          await conjectureSupplements(evidence),
          note,
          PROCESSING_CONSENT_VERSION,
        ),
      );
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  }
  return (
    <form
      className="tool-form"
      aria-label="Edit conjecture"
      onSubmit={(event) => void submit(event)}
    >
      <h3>Edit conjecture</h3>
      <p className="hint">
        Save a new version, then confirm its statement to start another literature review and audit.
        Previous reviews remain bound to their original source.
      </p>
      <Field label="Title" htmlFor="revision-title">
        <input
          id="revision-title"
          maxLength={1000}
          value={typed.title}
          onChange={(e) => setTyped({ ...typed, title: e.target.value })}
        />
      </Field>
      <Field label="Statement" htmlFor="revision-statement">
        <textarea
          id="revision-statement"
          rows={7}
          maxLength={20000}
          value={typed.statement}
          onChange={(e) => setTyped({ ...typed, statement: e.target.value })}
        />
      </Field>
      <div className="typed-statement-preview" aria-label="Statement preview">
        <LatexText source={typed.statement} />
      </div>
      <Field label="Background (optional)" htmlFor="revision-background">
        <textarea
          id="revision-background"
          rows={4}
          maxLength={50000}
          value={typed.background ?? ''}
          onChange={(e) => setTyped({ ...typed, background: e.target.value })}
        />
      </Field>
      <Field label="Origin (optional)" htmlFor="revision-origin">
        <input
          id="revision-origin"
          maxLength={2000}
          value={typed.origin ?? ''}
          onChange={(e) => setTyped({ ...typed, origin: e.target.value })}
        />
      </Field>
      <EvidencePicker value={evidence} onChange={setEvidence} />
      <AttachmentPreview files={evidence} />
      {current?.evidence?.length ? (
        <p className="hint">
          Existing attachments are kept when you add no files. Selecting new attachments replaces
          this version’s attachment set; earlier versions retain their files.
        </p>
      ) : null}
      <Field label="What changed" htmlFor="revision-note">
        <textarea
          id="revision-note"
          maxLength={2000}
          rows={2}
          value={note}
          onChange={(e) => setNote(e.target.value)}
        />
      </Field>
      <label className="checkbox">
        <input type="checkbox" checked={consent} onChange={(e) => setConsent(e.target.checked)} />
        <span>{PROCESSING_CONSENT_TEXT}</span>
      </label>
      <button className="button" disabled={busy}>
        {busy ? 'Saving…' : 'Save conjecture version'}
      </button>
      <InlineError error={error} />
    </form>
  );
}
