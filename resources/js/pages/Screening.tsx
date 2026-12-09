import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Button } from '@/components/ui/button';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

export default function Screening({
    journal,
    manuscript,
}: {
    journal: Journal;
    manuscript: { id: number; title: string };
}) {
    const url = `/editor/manuscripts/${manuscript.id}`;

    return (
        <JournalLayout journal={journal} title="Initial screening">
            <Link href={url} className="text-sm underline">
                {manuscript.title}
            </Link>
            <h1 className="mb-8 mt-4 font-serif text-5xl">Initial screening</h1>
            <Form action={`${url}/initial-screening`} method="post" className="grid max-w-xl gap-5">
                {({ errors, processing }) => (
                    <>
                        <AccountField
                            label="Plagiarism score (%)"
                            name="plagiarism_score"
                            type="number"
                            step="0.01"
                            min={0}
                            max={100}
                            required
                            error={errors.plagiarism_score}
                        />
                        <AccountField
                            label="Grammar score (%)"
                            name="grammar_score"
                            type="number"
                            step="0.01"
                            min={0}
                            max={100}
                            required
                            error={errors.grammar_score}
                        />
                        <AccountField
                            label="Scope assessment"
                            name="scope_assessment"
                            minLength={10}
                            required
                            error={errors.scope_assessment}
                        />
                        <label className="grid gap-2 text-sm">
                            Screening notes
                            <textarea
                                className="rounded-md border bg-background p-3"
                                name="initial_screening_notes"
                                rows={5}
                                minLength={10}
                                required
                            />
                            {errors.initial_screening_notes && (
                                <span className="text-destructive" role="alert">
                                    {errors.initial_screening_notes}
                                </span>
                            )}
                        </label>
                        <Button type="submit" disabled={processing} className="w-fit">
                            Complete screening
                        </Button>
                    </>
                )}
            </Form>
        </JournalLayout>
    );
}
