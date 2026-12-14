import { Form, Link } from '@inertiajs/react';
import { useState } from 'react';
import AccountField from '@/components/AccountField';
import { Button } from '@/components/ui/button';
import EditorialWorkspace, { type EditorialSubmission } from '@/layouts/EditorialWorkspace';
import type { Journal } from '@/layouts/JournalLayout';

export default function Production({
    journal,
    manuscript,
    scheduled,
    today,
    finalCopyedited,
    corrections,
}: {
    journal: Journal;
    manuscript: EditorialSubmission;
    scheduled: string | null;
    today: string;
    finalCopyedited: { id: number; name: string } | null;
    corrections: { proof_version: number; comments: string }[];
}) {
    const path = `/editor/manuscripts/${manuscript.id}`;
    const [publicationDate, setPublicationDate] = useState('');
    return (
        <EditorialWorkspace
            journal={journal}
            manuscript={manuscript}
            section="production"
            title="Publication preparation"
        >
            {finalCopyedited && (
                <p className="text-sm">
                    Copyedited file ·{' '}
                    <a className="underline" href={`${path}/copyediting/files/${finalCopyedited.id}`}>
                        {finalCopyedited.name}
                    </a>
                </p>
            )}
            {corrections.length > 0 && (
                <section className="my-5 grid gap-3 rounded-lg border p-4">
                    <h3 className="font-semibold">Author proof corrections</h3>
                    {corrections.map((item) => (
                        <div key={item.proof_version}>
                            <p className="text-sm font-medium">Proof {Math.max(1, item.proof_version)}</p>
                            <p className="whitespace-pre-wrap text-sm">{item.comments}</p>
                        </div>
                    ))}
                </section>
            )}
            {['accepted', 'in_copyediting'].includes(manuscript.status) && (
                <Link href={`${path}/copyediting`} className="text-sm underline">
                    Open copyediting
                </Link>
            )}
            {['in_production', 'proof_changes_requested'].includes(manuscript.status) && (
                <Form action={`${path}/upload-finalized`} method="post" className="mt-8 grid max-w-xl gap-5">
                    {({ errors, processing }) => (
                        <>
                            <AccountField
                                name="manuscript_file"
                                label="Publication proof (PDF up to 20 MB)"
                                type="file"
                                accept=".pdf"
                                required
                                error={errors.manuscript_file}
                            />
                            <Button type="submit" disabled={processing} className="w-fit">
                                {manuscript.status === 'proof_changes_requested'
                                    ? 'Send revised proof to author'
                                    : 'Send proof to author'}
                            </Button>
                        </>
                    )}
                </Form>
            )}
            {manuscript.status === 'awaiting_author_approval' && (
                <p className="mt-6 text-muted-foreground">The author must approve the proof before publication.</p>
            )}
            {manuscript.status === 'ready_for_publication' && (
                <p className="mt-6 text-sm">
                    <Link href={`${path}/versions`} className="underline">
                        Manage publication versions and galleys
                    </Link>
                </p>
            )}
            {scheduled && (
                <p className="mt-4 text-sm" role="status">
                    Scheduled for {scheduled} (UTC).
                </p>
            )}
            {manuscript.status === 'ready_for_publication' && !scheduled && (
                <Form action={`${path}/prepare-publication`} method="post" className="mt-8 grid max-w-xl gap-5">
                    {({ errors, processing }) => (
                        <>
                            <AccountField name="doi" label="DOI" required error={errors.doi} />
                            <AccountField name="volume" label="Volume" required error={errors.volume} />
                            <AccountField name="issue" label="Issue" required error={errors.issue} />
                            <AccountField name="page_range" label="Page range" required error={errors.page_range} />
                            <AccountField
                                name="publication_date"
                                label="Publication date"
                                type="date"
                                required
                                error={errors.publication_date}
                                value={publicationDate}
                                onChange={(event) => setPublicationDate(event.target.value)}
                            />
                            <p className="text-sm text-muted-foreground">A future date schedules the release in UTC.</p>
                            {errors.galleys && (
                                <p className="text-sm text-destructive" role="alert">
                                    {errors.galleys}
                                </p>
                            )}
                            <Button type="submit" disabled={processing} className="w-fit">
                                {publicationDate > today ? 'Schedule manuscript' : 'Publish manuscript'}
                            </Button>
                        </>
                    )}
                </Form>
            )}
        </EditorialWorkspace>
    );
}
