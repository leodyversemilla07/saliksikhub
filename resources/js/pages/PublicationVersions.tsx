import { Form, Link } from '@inertiajs/react';
import AccountField from '@/components/AccountField';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import JournalLayout, { PageNavigation, type Journal } from '@/layouts/JournalLayout';

type Metadata = {
    title: string | null;
    summary: string | null;
    keywords: string | null;
};

type Version = Metadata & {
    id: number;
    version_major: number;
    version_minor: number;
    version_stage: string;
    status: string;
    date_published: string | null;
    date_retracted: string | null;
    retraction_reason: string | null;
};

type Galley = {
    id: number;
    publication_id: number;
    label: string;
    locale: string;
    is_approved: boolean;
};

export default function PublicationVersions({
    journal,
    manuscript,
    versions,
    galleys,
    currentVersion,
    firstRelease,
    currentRetracted,
    page,
    lastPage,
}: {
    journal: Journal;
    manuscript: Metadata & { id: number; title: string };
    versions: Version[];
    galleys: Galley[];
    currentVersion: number | null;
    firstRelease: boolean;
    currentRetracted: boolean;
    page: number;
    lastPage: number;
}) {
    const manuscriptUrl = `/editor/manuscripts/${manuscript.id}`;
    const versionsUrl = `${manuscriptUrl}/versions`;
    return (
        <JournalLayout journal={journal} title="Publication versions">
            <div className="grid max-w-3xl gap-6">
                <Link
                    href={firstRelease ? `${manuscriptUrl}/prepare-publication` : manuscriptUrl}
                    className="w-fit text-sm underline"
                >
                    {firstRelease ? 'Back to publication preparation' : 'Back to manuscript'}
                </Link>
                <div>
                    <h1 className="font-serif text-4xl">Publication versions</h1>
                    <p className="mt-2 text-muted-foreground">{manuscript.title}</p>
                </div>
                {firstRelease
                    ? currentVersion === null && (
                          <Form action={`${versionsUrl}/initial`} method="post">
                              {({ processing }) => (
                                  <Button type="submit" disabled={processing}>
                                      Prepare first version
                                  </Button>
                              )}
                          </Form>
                      )
                    : !currentRetracted && (
                          <Card>
                              <CardHeader>
                                  <CardTitle>Draft a correction</CardTitle>
                              </CardHeader>
                              <CardContent>
                                  <MetadataForm url={versionsUrl} data={manuscript} />
                              </CardContent>
                          </Card>
                      )}
                {versions.map((version) => {
                    const versionUrl = `${versionsUrl}/${version.id}`;
                    const files = galleys.filter((galley) => galley.publication_id === version.id);
                    const scheduled = version.status === 'queued' && version.date_published !== null;
                    const draft = firstRelease
                        ? currentVersion === version.id && !scheduled && ['draft', 'queued'].includes(version.status)
                        : version.status === 'draft';
                    const pending = files.some((galley) => !galley.is_approved);
                    return (
                        <Card key={version.id}>
                            <CardHeader>
                                <div className="flex flex-wrap items-center gap-2">
                                    <CardTitle>
                                        Version {version.version_major}.{version.version_minor}
                                    </CardTitle>
                                    <Badge variant="secondary" className="capitalize">
                                        {version.version_stage.replaceAll('_', ' ')}
                                    </Badge>
                                    <Badge variant="outline" className="capitalize">
                                        {scheduled ? 'Scheduled' : version.status}
                                    </Badge>
                                    {currentVersion === version.id && (
                                        <Badge>{firstRelease ? 'First release' : 'Current'}</Badge>
                                    )}
                                </div>
                                {version.date_published && (
                                    <p className="text-sm text-muted-foreground">
                                        {scheduled
                                            ? `Release on ${version.date_published} (UTC)`
                                            : version.date_published}
                                    </p>
                                )}
                            </CardHeader>
                            <CardContent className="grid gap-4">
                                {draft && !firstRelease ? (
                                    <MetadataForm url={versionUrl} data={version} editing />
                                ) : (
                                    !draft && (
                                        <>
                                            <p className="font-medium">{version.title}</p>
                                            <p className="whitespace-pre-wrap text-sm">{version.summary}</p>
                                        </>
                                    )
                                )}
                                {(draft || files.length > 0) && (
                                    <GalleyFiles url={`${versionUrl}/galleys`} files={files} draft={draft} />
                                )}
                                {draft && pending && (
                                    <p className="text-sm text-muted-foreground">
                                        Approve or remove pending PDFs before publishing.
                                    </p>
                                )}
                                {scheduled && (
                                    <Form action={`${versionUrl}/schedule`} method="delete">
                                        {({ processing }) => (
                                            <Button type="submit" variant="outline" disabled={processing}>
                                                Cancel scheduled release
                                            </Button>
                                        )}
                                    </Form>
                                )}
                                {draft && !firstRelease && !currentRetracted && (
                                    <Form
                                        action={`${versionUrl}/publish`}
                                        method="post"
                                        errorBag={`publish-${version.id}`}
                                    >
                                        {({ errors, processing }) => (
                                            <div className="grid gap-2">
                                                {errors.galleys && (
                                                    <p className="text-sm text-destructive" role="alert">
                                                        {errors.galleys}
                                                    </p>
                                                )}
                                                <Button
                                                    type="submit"
                                                    className="w-fit"
                                                    disabled={processing || pending}
                                                >
                                                    Publish version
                                                </Button>
                                            </div>
                                        )}
                                    </Form>
                                )}
                                {draft && !firstRelease && !currentRetracted && (
                                    <ScheduleForm url={versionUrl} disabled={pending} />
                                )}
                                {version.status === 'published' && version.version_stage !== 'retracted' && (
                                    <RetractionForm url={versionUrl} current={currentVersion === version.id} />
                                )}
                                {version.version_stage === 'retracted' && (
                                    <p className="whitespace-pre-wrap text-sm">
                                        {version.date_retracted && `Retracted on ${version.date_retracted}. `}
                                        {version.retraction_reason}
                                    </p>
                                )}
                            </CardContent>
                        </Card>
                    );
                })}
                <PageNavigation page={page} lastPage={lastPage} url={(number) => `${versionsUrl}?page=${number}`} />
            </div>
        </JournalLayout>
    );
}

function ScheduleForm({ url, disabled }: { url: string; disabled: boolean }) {
    return (
        <Form
            action={`${url}/schedule`}
            method="post"
            errorBag={`${url}/schedule`}
            className="grid gap-2 border-t pt-4"
        >
            {({ errors, processing }) => (
                <>
                    <AccountField
                        name="date_published"
                        label="Release date (UTC)"
                        type="date"
                        required
                        error={errors.date_published}
                    />
                    {errors.galleys && (
                        <p className="text-sm text-destructive" role="alert">
                            {errors.galleys}
                        </p>
                    )}
                    <Button type="submit" variant="outline" className="w-fit" disabled={processing || disabled}>
                        Schedule release
                    </Button>
                </>
            )}
        </Form>
    );
}

function RetractionForm({ url, current }: { url: string; current: boolean }) {
    return (
        <details className="border-t pt-4">
            <summary className="w-fit cursor-pointer text-sm font-medium">Retract this version</summary>
            <Form action={`${url}/retract`} method="post" errorBag={`${url}/retract`} className="mt-3 grid gap-3">
                {({ errors, processing }) => (
                    <>
                        {current && (
                            <p className="text-sm text-muted-foreground">
                                The article URL will show a public retraction notice and downloads will close.
                            </p>
                        )}
                        <label className="grid gap-2 text-sm">
                            Retraction reason
                            <textarea
                                name="reason"
                                required
                                maxLength={5000}
                                rows={3}
                                aria-invalid={!!errors.reason}
                                className="rounded-md border bg-background px-3 py-2"
                            />
                        </label>
                        {errors.reason && (
                            <p className="text-sm text-destructive" role="alert">
                                {errors.reason}
                            </p>
                        )}
                        <Button type="submit" variant="destructive" className="w-fit" disabled={processing}>
                            Confirm retraction
                        </Button>
                    </>
                )}
            </Form>
        </details>
    );
}

function GalleyFiles({ url, files, draft }: { url: string; files: Galley[]; draft: boolean }) {
    return (
        <section className="grid gap-3 border-t pt-4">
            <h3 className="font-medium">Publication PDFs</h3>
            {files.length > 0 && (
                <ul className="divide-y">
                    {files.map((file) => {
                        const fileUrl = `${url}/${file.id}`;
                        return (
                            <li key={file.id} className="flex flex-wrap items-center gap-2 py-2 text-sm">
                                <a href={fileUrl} className="underline" hrefLang={file.locale}>
                                    {file.label}
                                </a>
                                {draft && (
                                    <>
                                        <Badge variant="outline">
                                            {file.is_approved ? 'Approved' : 'Pending approval'}
                                        </Badge>
                                        {!file.is_approved && (
                                            <Form
                                                action={`${fileUrl}/approve`}
                                                method="post"
                                                options={{ preserveScroll: true }}
                                            >
                                                {({ processing }) => (
                                                    <Button
                                                        type="submit"
                                                        variant="outline"
                                                        size="sm"
                                                        disabled={processing}
                                                    >
                                                        Approve PDF
                                                    </Button>
                                                )}
                                            </Form>
                                        )}
                                        <Form action={fileUrl} method="delete" options={{ preserveScroll: true }}>
                                            {({ processing }) => (
                                                <Button type="submit" variant="ghost" size="sm" disabled={processing}>
                                                    Remove PDF
                                                </Button>
                                            )}
                                        </Form>
                                    </>
                                )}
                            </li>
                        );
                    })}
                </ul>
            )}
            {draft && (
                <Form
                    action={url}
                    method="post"
                    className="grid gap-3"
                    errorBag={url}
                    options={{ preserveScroll: true }}
                    resetOnSuccess
                >
                    {({ errors, processing }) => (
                        <>
                            <AccountField
                                name="label"
                                label="PDF label"
                                required
                                maxLength={50}
                                defaultValue="PDF"
                                error={errors.label}
                            />
                            <AccountField
                                name="file"
                                label="PDF file (up to 20 MB)"
                                type="file"
                                required
                                accept="application/pdf"
                                error={errors.file}
                            />
                            <Button type="submit" variant="outline" className="w-fit" disabled={processing}>
                                Upload PDF
                            </Button>
                        </>
                    )}
                </Form>
            )}
        </section>
    );
}

function MetadataForm({ url, data, editing = false }: { url: string; data: Metadata; editing?: boolean }) {
    return (
        <Form action={url} method={editing ? 'put' : 'post'} className="grid gap-4">
            {({ errors, processing }) => (
                <>
                    <AccountField
                        name="title"
                        label="Article title"
                        required
                        maxLength={255}
                        defaultValue={data.title ?? ''}
                        error={errors.title}
                    />
                    <label className="grid gap-2 text-sm">
                        Abstract
                        <textarea
                            name="summary"
                            required
                            defaultValue={data.summary ?? ''}
                            rows={5}
                            maxLength={50000}
                            aria-invalid={!!errors.summary}
                            className="rounded-md border bg-background px-3 py-2"
                        />
                        {errors.summary && <span className="text-destructive">{errors.summary}</span>}
                    </label>
                    <AccountField
                        name="keywords"
                        label="Keywords"
                        required
                        maxLength={4000}
                        defaultValue={data.keywords ?? ''}
                        error={errors.keywords}
                    />
                    <Button type="submit" variant="outline" className="w-fit" disabled={processing}>
                        {editing ? 'Save draft' : 'Create draft'}
                    </Button>
                </>
            )}
        </Form>
    );
}
