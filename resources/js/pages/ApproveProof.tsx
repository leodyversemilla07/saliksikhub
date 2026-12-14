import { Form, Link } from '@inertiajs/react';
import { Button, buttonVariants } from '@/components/ui/button';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

export default function ApproveProof({
    journal,
    manuscript,
}: {
    journal: Journal;
    manuscript: { id: number; title: string; status: string; proof_version: number };
}) {
    const path = `/author/manuscripts/${manuscript.id}`;
    return (
        <JournalLayout journal={journal} title="Publication proof">
            <Link href={path} className="text-sm underline">
                {manuscript.title}
            </Link>
            <h1 className="mb-4 mt-4 font-serif text-5xl">Publication proof</h1>
            <p className="mb-4 text-sm text-muted-foreground">Proof {Math.max(1, manuscript.proof_version)}</p>
            <a
                href={`${path}/proof`}
                className={buttonVariants({ variant: 'outline' })}
                target="_blank"
                rel="noreferrer"
            >
                Read proof (PDF)
            </a>
            {manuscript.status === 'proof_changes_requested' && (
                <p className="mt-4 text-sm">
                    Your correction request is with production. You can review the revised proof when it is ready.
                </p>
            )}
            {manuscript.status === 'awaiting_author_approval' && (
                <div className="mt-6 grid max-w-xl gap-6">
                    <Form action={`${path}/approve`} method="post">
                        {({ errors, processing }) => (
                            <>
                                <input type="hidden" name="proof_version" value={manuscript.proof_version} />
                                <Button type="submit" disabled={processing}>
                                    Approve for publication
                                </Button>
                                {errors.proof_version && (
                                    <p role="alert" className="mt-2 text-sm text-destructive">
                                        {errors.proof_version}
                                    </p>
                                )}
                            </>
                        )}
                    </Form>
                    <Form
                        action={`${path}/proof-corrections`}
                        method="post"
                        className="grid gap-3 rounded-lg border p-4"
                    >
                        {({ errors, processing }) => (
                            <>
                                <input type="hidden" name="proof_version" value={manuscript.proof_version} />
                                <label className="grid gap-2 text-sm">
                                    Requested corrections
                                    <textarea
                                        name="comments"
                                        rows={4}
                                        required
                                        maxLength={6000}
                                        className="rounded-md border bg-background p-3"
                                    />
                                </label>
                                {(errors.comments || errors.proof_version) && (
                                    <p role="alert" className="text-sm text-destructive">
                                        {errors.comments ?? errors.proof_version}
                                    </p>
                                )}
                                <Button type="submit" variant="outline" className="w-fit" disabled={processing}>
                                    Request proof corrections
                                </Button>
                            </>
                        )}
                    </Form>
                </div>
            )}
        </JournalLayout>
    );
}
