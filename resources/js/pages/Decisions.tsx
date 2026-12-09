import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

export type Decision = {
    id: number;
    decision_type: string;
    comments_to_author: string | null;
    decision_date: string | null;
    revision_deadline: string | null;
};

export default function Decisions({
    journal,
    manuscript,
    decisions,
    canDecide,
}: {
    journal: Journal;
    manuscript: { id: number; title: string };
    decisions: Decision[];
    canDecide: boolean;
}) {
    const path = `/editor/manuscripts/${manuscript.id}`;
    return (
        <JournalLayout journal={journal} title="Editorial decisions">
            <Link href={path} className="text-sm underline">
                {manuscript.title}
            </Link>
            <h1 className="mb-8 mt-4 font-serif text-5xl">Editorial decisions</h1>
            {canDecide && (
                <Form action={`${path}/decision`} method="post" className="mb-10 grid max-w-xl gap-5">
                    {({ processing, errors }) => (
                        <>
                            <label className="grid gap-2 text-sm">
                                Decision
                                <select
                                    name="decision"
                                    defaultValue=""
                                    required
                                    className="rounded-md border bg-background px-3 py-2"
                                >
                                    <option value="">Select a decision</option>
                                    <option value="accept">Accept</option>
                                    <option value="minor_revision">Minor revision</option>
                                    <option value="major_revision">Major revision</option>
                                    <option value="reject">Reject</option>
                                </select>
                                {errors.decision && (
                                    <span className="text-destructive" role="alert">
                                        {errors.decision}
                                    </span>
                                )}
                            </label>
                            <label className="grid gap-2 text-sm">
                                Comments for the author
                                <textarea
                                    name="comments"
                                    className="rounded-md border bg-background p-3"
                                    rows={6}
                                    minLength={10}
                                    required
                                />
                                {errors.comments && (
                                    <span className="text-destructive" role="alert">
                                        {errors.comments}
                                    </span>
                                )}
                            </label>
                            <AccountField
                                name="revision_deadline"
                                label="Revision deadline (optional)"
                                type="date"
                                error={errors.revision_deadline}
                            />
                            <Button type="submit" disabled={processing} className="w-fit">
                                Record decision
                            </Button>
                        </>
                    )}
                </Form>
            )}
            <DecisionList decisions={decisions} />
        </JournalLayout>
    );
}

export function DecisionList({ decisions }: { decisions: Decision[] }) {
    if (!decisions.length) return <p className="text-muted-foreground">No editorial decisions recorded.</p>;

    return (
        <div className="grid max-w-3xl gap-4">
            {decisions.map((decision) => (
                <Card key={decision.id}>
                    <CardHeader>
                        <CardTitle className="capitalize">{decision.decision_type.replaceAll('_', ' ')}</CardTitle>
                        <div className="flex flex-wrap items-center gap-4 text-sm text-muted-foreground">
                            {decision.decision_date && (
                                <time dateTime={decision.decision_date}>{decision.decision_date.slice(0, 10)}</time>
                            )}
                            {decision.revision_deadline && (
                                <Badge variant="outline">Revision due {decision.revision_deadline}</Badge>
                            )}
                        </div>
                    </CardHeader>
                    {decision.comments_to_author && (
                        <CardContent className="whitespace-pre-wrap">{decision.comments_to_author}</CardContent>
                    )}
                </Card>
            ))}
        </div>
    );
}
