import { Form, Link } from '@inertiajs/react';
import { Button, buttonVariants } from '@/components/ui/button';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

export default function ApproveProof({
    journal,
    manuscript,
}: {
    journal: Journal;
    manuscript: { id: number; title: string; status: string };
}) {
    const path = `/author/manuscripts/${manuscript.id}`;
    return (
        <JournalLayout journal={journal} title="Publication proof">
            <Link href={path} className="text-sm underline">
                {manuscript.title}
            </Link>
            <h1 className="mb-8 mt-4 font-serif text-5xl">Publication proof</h1>
            <a
                href={`${path}/proof`}
                className={buttonVariants({ variant: 'outline' })}
                target="_blank"
                rel="noreferrer"
            >
                Read proof (PDF)
            </a>
            {manuscript.status === 'awaiting_author_approval' && (
                <Form action={`${path}/approve`} method="post" className="mt-6">
                    {({ processing }) => (
                        <Button type="submit" disabled={processing}>
                            Approve for publication
                        </Button>
                    )}
                </Form>
            )}
        </JournalLayout>
    );
}
