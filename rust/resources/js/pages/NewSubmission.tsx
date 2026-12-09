import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Button } from '@/components/ui/button';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

export default function NewSubmission({ journal }: { journal: Journal }) {
    return (
        <JournalLayout journal={journal} title="New manuscript">
            <Link href="/author/manuscripts/index" className="text-sm underline">
                My submissions
            </Link>
            <h1 className="mb-8 mt-4 font-serif text-5xl">New manuscript</h1>
            <Form action="/author/manuscripts" method="post" className="grid max-w-2xl gap-5">
                {({ errors, processing, progress }) => (
                    <>
                        <AccountField
                            name="title"
                            label="Title"
                            minLength={10}
                            maxLength={255}
                            required
                            error={errors.title}
                        />
                        <AccountField name="authors" label="Authors" minLength={3} required error={errors.authors} />
                        <label className="grid gap-2 text-sm">
                            Abstract
                            <textarea
                                className="rounded-md border bg-background p-3"
                                name="abstract_text"
                                rows={7}
                                minLength={100}
                                required
                            />
                            {errors.abstract_text && (
                                <span className="text-destructive" role="alert">
                                    {errors.abstract_text}
                                </span>
                            )}
                        </label>
                        <AccountField name="keywords" label="Keywords" minLength={3} required error={errors.keywords} />
                        <AccountField
                            name="manuscript"
                            label="Manuscript (.docx, up to 10 MB)"
                            type="file"
                            accept=".docx"
                            required
                            error={errors.manuscript}
                        />
                        {progress && (
                            <progress
                                className="w-full"
                                aria-label="Upload progress"
                                max={100}
                                value={progress.percentage}
                            />
                        )}
                        <Button type="submit" disabled={processing} className="w-fit">
                            Submit manuscript
                        </Button>
                    </>
                )}
            </Form>
        </JournalLayout>
    );
}
