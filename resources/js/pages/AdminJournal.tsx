import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { ImageUpload, StatusField } from '@/components/AdminCatalogFields';
import { Button } from '@/components/ui/button';
import JournalLayout from '@/layouts/JournalLayout';
import { reviewModes, type ReviewMode } from '@/lib/review-modes';

type JournalRecord = {
    id: number;
    institution_id: number;
    name: string;
    slug: string;
    abbreviation: string | null;
    description: string | null;
    issn: string | null;
    eissn: string | null;
    submission_guidelines: string | null;
    review_policy: string | null;
    review_mode: ReviewMode;
    review_reminders: boolean;
    publication_frequency: string | null;
    is_active: boolean;
};

export default function AdminJournal({
    record,
    institutions,
    canMove,
}: {
    record: JournalRecord | null;
    institutions: { id: number; name: string; is_active: boolean }[];
    canMove: boolean;
}) {
    const path = record ? `/admin/journals/${record.id}` : '/admin/journals';
    const title = record ? 'Edit journal' : 'Add journal';

    return (
        <JournalLayout journal={null} title={title}>
            <Link href="/admin/journals" className="text-sm underline">
                Journals
            </Link>
            <h1 className="mb-8 mt-4 font-serif text-5xl">{title}</h1>
            <div className="grid max-w-2xl gap-8">
                <Form action={path} method={record ? 'put' : 'post'} className="grid gap-4">
                    {({ errors, processing }) => (
                        <>
                            {canMove && (
                                <label className="grid gap-2 text-sm">
                                    Institution
                                    <select
                                        name="institution_id"
                                        defaultValue={record?.institution_id ?? ''}
                                        required
                                        className="rounded-md border bg-background px-3 py-2"
                                    >
                                        <option value="">Select an institution</option>
                                        {institutions.map((institution) => (
                                            <option key={institution.id} value={institution.id}>
                                                {institution.name}
                                                {institution.is_active ? '' : ' (inactive)'}
                                            </option>
                                        ))}
                                    </select>
                                    {errors.institution_id && (
                                        <span className="text-destructive" role="alert">
                                            {errors.institution_id}
                                        </span>
                                    )}
                                </label>
                            )}
                            <AccountField
                                name="name"
                                label="Journal name"
                                maxLength={255}
                                required
                                defaultValue={record?.name}
                                error={errors.name}
                            />
                            <AccountField
                                name="abbreviation"
                                label="Abbreviation"
                                maxLength={50}
                                defaultValue={record?.abbreviation ?? ''}
                                error={errors.abbreviation}
                            />
                            <div className="grid gap-4 sm:grid-cols-2">
                                <AccountField
                                    name="issn"
                                    label="ISSN"
                                    maxLength={20}
                                    defaultValue={record?.issn ?? ''}
                                    error={errors.issn}
                                />
                                <AccountField
                                    name="eissn"
                                    label="eISSN"
                                    maxLength={20}
                                    defaultValue={record?.eissn ?? ''}
                                    error={errors.eissn}
                                />
                            </div>
                            <AccountField
                                name="publication_frequency"
                                label="Publication frequency"
                                maxLength={100}
                                defaultValue={record?.publication_frequency ?? ''}
                                error={errors.publication_frequency}
                            />
                            <label className="grid gap-2 text-sm">
                                Description
                                <textarea
                                    name="description"
                                    rows={4}
                                    maxLength={2000}
                                    defaultValue={record?.description ?? ''}
                                    className="rounded-md border bg-background p-3"
                                />
                                {errors.description && (
                                    <span className="text-destructive" role="alert">
                                        {errors.description}
                                    </span>
                                )}
                            </label>
                            <label className="grid gap-2 text-sm">
                                Submission guidelines
                                <textarea
                                    name="submission_guidelines"
                                    rows={5}
                                    defaultValue={record?.submission_guidelines ?? ''}
                                    className="rounded-md border bg-background p-3"
                                />
                            </label>
                            <label className="grid gap-2 text-sm">
                                Review policy
                                <textarea
                                    name="review_policy"
                                    rows={5}
                                    defaultValue={record?.review_policy ?? ''}
                                    className="rounded-md border bg-background p-3"
                                />
                            </label>
                            <fieldset className="grid gap-4 rounded-lg border p-4">
                                <legend className="px-2 font-medium">Peer review</legend>
                                <label className="grid gap-2 text-sm">
                                    Review mode for new rounds
                                    <select
                                        name="review_mode"
                                        defaultValue={record?.review_mode ?? 'single_anonymous'}
                                        className="rounded-md border bg-background px-3 py-2"
                                    >
                                        {Object.entries(reviewModes).map(([value, label]) => (
                                            <option key={value} value={value}>
                                                {label}
                                            </option>
                                        ))}
                                    </select>
                                    <span className="text-muted-foreground">
                                        Double-anonymous hides both identities. Single-anonymous shows author names to
                                        reviewers. Open review also shows the names of reviewers who completed a report
                                        when the round closes.
                                    </span>
                                    {errors.review_mode && (
                                        <span role="alert" className="text-destructive">
                                            {errors.review_mode}
                                        </span>
                                    )}
                                </label>
                                <label className="grid gap-2 text-sm">
                                    Overdue review reminders
                                    <select
                                        name="review_reminders"
                                        defaultValue={record?.review_reminders ? '1' : '0'}
                                        className="rounded-md border bg-background px-3 py-2"
                                    >
                                        <option value="0">Off</option>
                                        <option value="1">On</option>
                                    </select>
                                    <span className="text-muted-foreground">
                                        Send an in-app reminder when an invitation response or report is overdue.
                                    </span>
                                    {errors.review_reminders && (
                                        <span role="alert" className="text-destructive">
                                            {errors.review_reminders}
                                        </span>
                                    )}
                                </label>
                            </fieldset>
                            <StatusField active={record?.is_active} />
                            <Button type="submit" disabled={processing} className="w-fit">
                                Save journal
                            </Button>
                        </>
                    )}
                </Form>
                {record && (
                    <>
                        <Link
                            href={`${path}/review-forms`}
                            className="w-fit text-sm font-medium underline underline-offset-4"
                        >
                            Manage review forms
                        </Link>
                        <section className="grid gap-6 border-t pt-6">
                            <ImageUpload
                                path={`${path}/logo`}
                                label="Journal logo (up to 2 MB)"
                                buttonLabel="Upload logo"
                            />
                            <ImageUpload
                                path={`${path}/cover`}
                                label="Cover image (up to 4 MB)"
                                buttonLabel="Upload cover"
                            />
                        </section>
                        {canMove && (
                            <Form
                                action={path}
                                method="delete"
                                onBefore={() => window.confirm('Delete this journal and its CMS content?')}
                                className="border-t pt-6"
                            >
                                {({ processing }) => (
                                    <Button type="submit" variant="destructive" disabled={processing}>
                                        Delete journal
                                    </Button>
                                )}
                            </Form>
                        )}
                    </>
                )}
            </div>
        </JournalLayout>
    );
}
