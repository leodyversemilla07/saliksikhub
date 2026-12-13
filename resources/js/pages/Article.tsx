import { Link } from '@inertiajs/react';
import { Fragment } from 'react';
import { Authors, type Article } from '@/components/publications';
import { buttonVariants } from '@/components/ui/button';
import JournalLayout, { type Journal } from '@/layouts/JournalLayout';

export default function ArticlePage({
    journal,
    article,
    version,
    galleys,
    retraction,
    pdfBase,
    requiresSubscription,
    showSubscriptionSignIn,
    showSubscriptionPlans,
}: {
    journal: Journal;
    article: Article;
    version: string | null;
    galleys: { id: number; label: string; locale: string; mime_type: string; external_host: string | null }[];
    retraction: { date: string | null; reason: string | null } | null;
    pdfBase: string | null;
    requiresSubscription: boolean;
    showSubscriptionSignIn: boolean;
    showSubscriptionPlans: boolean;
}) {
    const articleUrl = pdfBase ?? (article.slug && `/manuscripts/${encodeURIComponent(article.slug)}`);
    const showProof =
        article.has_pdf && !galleys.some((galley) => galley.mime_type === 'application/pdf' && !galley.external_host);
    return (
        <JournalLayout journal={journal} title={article.title}>
            <article className="max-w-3xl">
                <h1 className="font-serif text-5xl">{article.title}</h1>
                <p className="mt-4 text-muted-foreground">
                    <Authors authors={article.authors} />
                </p>
                {article.publication_date && (
                    <p className="mt-2 text-sm text-muted-foreground">{article.publication_date}</p>
                )}
                {version && <p className="mt-2 text-sm text-muted-foreground">Version {version}</p>}
                {article.doi && (
                    <p className="mt-3">
                        <a
                            className="underline"
                            href={`https://doi.org/${article.doi.split('/').map(encodeURIComponent).join('/')}`}
                        >
                            {article.doi}
                        </a>
                    </p>
                )}
                {(galleys.length > 0 || showProof) && articleUrl && (
                    <div className="mt-5 flex flex-wrap gap-2">
                        {galleys.map((galley) => (
                            <Fragment key={galley.id}>
                                <a
                                    href={`${articleUrl}/galleys/${galley.id}`}
                                    hrefLang={galley.locale}
                                    referrerPolicy={galley.external_host ? 'no-referrer' : undefined}
                                    className={buttonVariants({ variant: 'outline' })}
                                >
                                    {galley.label}
                                    {galley.external_host && (
                                        <span className="text-muted-foreground">({galley.external_host})</span>
                                    )}
                                </a>
                                {!galley.external_host &&
                                    ['application/xml', 'text/xml'].includes(galley.mime_type) && (
                                        <a
                                            href={`${articleUrl}/galleys/${galley.id}?download=true`}
                                            hrefLang={galley.locale}
                                            className={buttonVariants({ variant: 'ghost' })}
                                            aria-label={`Download XML source for ${galley.label}`}
                                        >
                                            Download XML
                                        </a>
                                    )}
                            </Fragment>
                        ))}
                        {showProof && (
                            <a href={`${articleUrl}/pdf`} className={buttonVariants({ variant: 'outline' })}>
                                Read PDF
                            </a>
                        )}
                    </div>
                )}
                {requiresSubscription && (
                    <p className="mt-5 rounded-md border px-4 py-3 text-sm">
                        Full text requires a subscription to {journal.name}.
                        {showSubscriptionPlans && (
                            <Link href={`/journals/${journal.id}/subscriptions`} className="ml-2 underline">
                                View plans
                            </Link>
                        )}
                        {showSubscriptionSignIn && (
                            <Link href="/login" className="ml-2 underline">
                                Sign in
                            </Link>
                        )}
                    </p>
                )}
                {retraction ? (
                    <section
                        className="mt-8 rounded-lg border border-destructive/40 p-5"
                        aria-labelledby="retraction-heading"
                    >
                        <h2 id="retraction-heading" className="font-serif text-3xl">
                            Retraction notice
                        </h2>
                        <p className="mt-2 font-medium">
                            {retraction.date
                                ? `This article was retracted on ${retraction.date}.`
                                : 'This article has been retracted.'}
                        </p>
                        {retraction.reason && <p className="mt-3 whitespace-pre-wrap">{retraction.reason}</p>}
                    </section>
                ) : (
                    <>
                        <h2 className="mb-3 mt-8 font-serif text-3xl">Abstract</h2>
                        <p className="whitespace-pre-wrap">{article.abstract}</p>
                        {article.keywords && (
                            <p className="mt-6">
                                <strong>Keywords </strong>
                                {article.keywords}
                            </p>
                        )}
                    </>
                )}
            </article>
        </JournalLayout>
    );
}
