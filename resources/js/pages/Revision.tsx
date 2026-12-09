import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Button } from '@/components/ui/button';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';
import { DecisionList, type Decision } from './Decisions';

export default function Revision({
    journal,
    manuscript,
    decision,
}: {
    journal: Journal;
    manuscript: { id: number; title: string };
    decision: Decision | null;
}) {
    const path = `/author/manuscripts/${manuscript.id}`;
    return (
        <JournalLayout journal={journal} title="Submit a revision">
            <Link href={path} className="text-sm underline">
                {manuscript.title}
            </Link>
            <h1 className="mb-8 mt-4 font-serif text-5xl">Submit a revision</h1>
            {decision && <DecisionList decisions={[decision]} />}
            <Form action={`${path}/revision`} method="post" className="mt-8 grid max-w-2xl gap-5">
                {({ errors, processing }) => (
                    <>
                        <AccountField
                            name="revised_manuscript"
                            label="Revised manuscript (.pdf, up to 10 MB)"
                            type="file"
                            accept=".pdf"
                            required
                            error={errors.revised_manuscript}
                        />
                        <label className="grid gap-2 text-sm">
                            Revision comments
                            <textarea
                                className="rounded-md border bg-background p-3"
                                name="revision_comments"
                                rows={6}
                                minLength={10}
                                required
                            />
                            {errors.revision_comments && (
                                <span className="text-destructive" role="alert">
                                    {errors.revision_comments}
                                </span>
                            )}
                        </label>
                        <Button type="submit" disabled={processing} className="w-fit">
                            Submit revision
                        </Button>
                    </>
                )}
            </Form>
        </JournalLayout>
    );
}
